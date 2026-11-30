use std::{env, io};

pub(super) struct CensusHeap;

impl CensusHeap {
    pub(super) fn configure() -> io::Result<()> {
        let Some(directory) = env::var_os("OF_CENSUS_HEAP_DIR") else {
            if env::var_os("OF_CENSUS_HEAP_GIB").is_some() {
                return Err(io::Error::other(
                    "OF_CENSUS_HEAP_GIB requires OF_CENSUS_HEAP_DIR",
                ));
            }
            return Ok(());
        };
        #[cfg(windows)]
        {
            let gib = env::var_os("OF_CENSUS_HEAP_GIB").unwrap_or_else(|| "64".into());
            let bytes = gib
                .to_str()
                .and_then(|n| n.parse::<usize>().ok())
                .filter(|n| *n > 0)
                .and_then(|n| n.checked_mul(1 << 30))
                .ok_or_else(|| io::Error::other("OF_CENSUS_HEAP_GIB must be a positive number of GiB that fits the address space"))?;
            Self::map(std::path::Path::new(&directory), bytes)
                .map_err(|error| io::Error::new(error.kind(), format!("{directory:?}: {error}")))
        }
        #[cfg(not(windows))]
        {
            let _ = directory;
            Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "OF_CENSUS_HEAP_DIR is supported on Windows",
            ))
        }
    }

    #[cfg(windows)]
    fn map(directory: &std::path::Path, bytes: usize) -> io::Result<()> {
        use memmap2::MmapMut;
        use std::ffi::c_void;
        use std::fs::OpenOptions;
        use std::os::windows::fs::OpenOptionsExt;
        use std::ptr;

        // libmimalloc-sys builds mimalloc v3 for both census binaries. Its
        // public C interface can take externally owned, already mapped arenas.
        unsafe extern "C" {
            fn mi_manage_os_memory_ex(
                start: *mut c_void,
                size: usize,
                committed: bool,
                pinned: bool,
                zero: bool,
                numa_node: i32,
                exclusive: bool,
                arena_id: *mut *mut c_void,
            ) -> bool;
        }

        const FILE_FLAG_DELETE_ON_CLOSE: u32 = 0x0400_0000;
        let directory = directory.canonicalize()?;
        let path = directory.join(format!("open-football-census-{}.heap", std::process::id()));
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .share_mode(0)
            .custom_flags(FILE_FLAG_DELETE_ON_CLOSE)
            .open(&path)?;
        file.set_len(bytes as u64)?;
        // SAFETY: create_new and exclusive sharing prevent another handle
        // from writing or truncating this file while mimalloc uses it.
        let mut mapping = unsafe { MmapMut::map_mut(&file)? };
        // v3's allocation bitmap fits an 8 GiB arena. Register larger files
        // as disjoint regions so the bitmap fits for each one.
        let max_arena = usize::try_from(8u64 << 30).unwrap_or(usize::MAX);
        let start = mapping.as_mut_ptr();
        let mut offset = 0;
        while offset < bytes {
            let length = max_arena.min(bytes - offset);
            // SAFETY: each region is writable, disjoint from earlier arenas
            // and owned by this mapping. Pinned prevents allocator decommit;
            // Windows can still page it out. Zeroing is left to mimalloc.
            let accepted = unsafe {
                mi_manage_os_memory_ex(
                    start.add(offset).cast(),
                    length,
                    true,
                    true,
                    false,
                    -1,
                    false,
                    ptr::null_mut(),
                )
            };
            if !accepted {
                if offset > 0 {
                    // An earlier arena already has live pointers into the view.
                    std::mem::forget(mapping);
                }
                return Err(io::Error::other(
                    "mimalloc declined the census heap mapping",
                ));
            }
            offset += length;
        }
        // The allocator can use the mapped addresses until process teardown.
        // Windows releases the view and deletes the file even on forced exit.
        std::mem::forget(mapping);
        eprintln!("census heap backing={path:?} bytes={bytes}");
        Ok(())
    }
}
