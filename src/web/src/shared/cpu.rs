//! The machine's CPU as the home page and the worker list report it.
//!
//! A brand string describes one socket, so a dual-socket server used to show
//! the same single-CPU label as a desktop. The package count comes from the
//! platform, and multi-socket machines get an `Nx ` prefix in front of the
//! brand that every socket reports.

use std::thread::available_parallelism;

use sysinfo::{CpuRefreshKind, RefreshKind, System};

pub struct CpuReport;

impl CpuReport {
    /// Logical CPU thread count of the local machine.
    pub fn cores() -> usize {
        available_parallelism().map(|n| n.get()).unwrap_or(1)
    }

    /// Brand string of the local machine, prefixed with its socket count when
    /// it has more than one.
    pub fn brand() -> String {
        let brand =
            System::new_with_specifics(RefreshKind::nothing().with_cpu(CpuRefreshKind::nothing()))
                .ok()
                .and_then(|sys| sys.cpus().first().map(|cpu| cpu.brand().trim().to_string()))
                .filter(|brand| !brand.is_empty())
                .unwrap_or_else(|| "Unknown CPU".to_string());

        Self::labelled(brand, platform::Packages::count())
    }

    /// Prefixes a single-socket brand string with the package count. A machine
    /// with one socket reports the brand exactly as the CPU does.
    fn labelled(brand: String, packages: usize) -> String {
        if packages > 1 {
            format!("{packages}x {brand}")
        } else {
            brand
        }
    }
}

#[cfg(target_os = "windows")]
mod platform {
    use std::mem::size_of;
    use std::ptr::{null_mut, read_unaligned};
    use std::slice;

    use windows_sys::Win32::System::SystemInformation::{
        GetLogicalProcessorInformationEx, RelationProcessorPackage,
        SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX,
    };

    pub(super) struct Packages;

    impl Packages {
        pub(super) fn count() -> usize {
            let mut length = 0u32;
            // A null buffer asks for the size the package entries need. The
            // call reports failure with the length filled in, which is the
            // documented way to size the buffer.
            unsafe {
                GetLogicalProcessorInformationEx(RelationProcessorPackage, null_mut(), &mut length);
            }
            if length == 0 {
                return 1;
            }

            let entry_size = size_of::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX>();
            let mut buffer = vec![
                SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX::default();
                (length as usize).div_ceil(entry_size)
            ];
            let ok = unsafe {
                GetLogicalProcessorInformationEx(
                    RelationProcessorPackage,
                    buffer.as_mut_ptr(),
                    &mut length,
                )
            };
            if ok == 0 {
                return 1;
            }

            Self::entries(&buffer, length as usize).max(1)
        }

        /// Walks the variable-length entries `count()` just filled. Each entry
        /// starts with a fixed header whose `Size` gives the stride.
        fn entries(buffer: &[SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX], length: usize) -> usize {
            let bytes = unsafe { slice::from_raw_parts(buffer.as_ptr().cast::<u8>(), length) };
            let mut offset = 0;
            let mut count = 0;
            while offset + size_of::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX>() <= bytes.len() {
                let header = unsafe {
                    read_unaligned(
                        bytes
                            .as_ptr()
                            .add(offset)
                            .cast::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX>(),
                    )
                };
                if header.Size == 0 {
                    break;
                }
                count += 1;
                offset += header.Size as usize;
            }
            count
        }
    }
}

#[cfg(target_os = "linux")]
mod platform {
    use std::collections::BTreeSet;
    use std::fs;

    pub(super) struct Packages;

    impl Packages {
        pub(super) fn count() -> usize {
            Self::from_sysfs().or_else(Self::from_cpuinfo).unwrap_or(1)
        }

        /// One `physical_package_id` file per logical CPU; the distinct ids are
        /// the installed sockets.
        fn from_sysfs() -> Option<usize> {
            let mut ids = BTreeSet::new();
            for entry in fs::read_dir("/sys/devices/system/cpu").ok()?.flatten() {
                let name = entry.file_name();
                let Some(name) = name.to_str() else {
                    continue;
                };
                if !Self::is_cpu_name(name) {
                    continue;
                }
                let path = entry.path().join("topology/physical_package_id");
                let Ok(id) = fs::read_to_string(path) else {
                    continue;
                };
                if let Ok(id) = id.trim().parse::<u32>() {
                    ids.insert(id);
                }
            }
            (!ids.is_empty()).then_some(ids.len())
        }

        fn is_cpu_name(name: &str) -> bool {
            name.strip_prefix("cpu")
                .is_some_and(|index| !index.is_empty() && index.bytes().all(|b| b.is_ascii_digit()))
        }

        /// Containers can expose a CPU tree without topology files, but
        /// `/proc/cpuinfo` still carries the package id of each processor.
        fn from_cpuinfo() -> Option<usize> {
            let cpuinfo = fs::read_to_string("/proc/cpuinfo").ok()?;
            let mut ids = BTreeSet::new();
            for line in cpuinfo.lines() {
                let Some((key, value)) = line.split_once(':') else {
                    continue;
                };
                if key.trim() == "physical id" {
                    ids.insert(value.trim().to_string());
                }
            }
            (!ids.is_empty()).then_some(ids.len())
        }
    }
}

#[cfg(not(any(target_os = "windows", target_os = "linux")))]
mod platform {
    pub(super) struct Packages;

    impl Packages {
        pub(super) fn count() -> usize {
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::CpuReport;

    #[test]
    fn a_single_package_keeps_the_brand_unprefixed() {
        assert_eq!(
            CpuReport::labelled("Intel(R) Xeon(R) CPU E5-2630 v3 @ 2.40GHz".to_string(), 1),
            "Intel(R) Xeon(R) CPU E5-2630 v3 @ 2.40GHz"
        );
    }

    #[test]
    fn multiple_packages_are_counted_in_front_of_the_brand() {
        assert_eq!(
            CpuReport::labelled("Intel(R) Xeon(R) CPU E5-2630 v3 @ 2.40GHz".to_string(), 2),
            "2x Intel(R) Xeon(R) CPU E5-2630 v3 @ 2.40GHz"
        );
    }

    #[test]
    fn a_missing_package_count_stays_unprefixed() {
        assert_eq!(
            CpuReport::labelled("Unknown CPU".to_string(), 0),
            "Unknown CPU"
        );
    }
}
