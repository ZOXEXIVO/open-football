//! Working meshes for one detail level. Assembly takes ownership of each
//! loose part, so a joined sleeve or collar leaves no unused GPU buffers.
use crate::render::mesh::Mesh;

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Piece(pub(super) usize);

#[derive(Default)]
pub(crate) struct Drafts(Vec<Option<Mesh>>);

impl Drafts {
    pub(super) fn add(&mut self, mesh: Mesh) -> Piece {
        let index = self.0.len();
        self.0.push(Some(mesh));
        Piece(index)
    }

    pub(crate) fn get(&self, piece: &Piece) -> Option<&Mesh> {
        self.0[piece.0].as_ref()
    }

    pub(super) fn remove(&mut self, piece: &Piece) -> Option<Mesh> {
        self.0[piece.0].take()
    }

    pub(super) fn finish<T, E>(
        self,
        mut upload: impl FnMut(Mesh) -> Result<T, E>,
    ) -> Result<Vec<Option<T>>, E> {
        self.0
            .into_iter()
            .map(|mesh| mesh.map(&mut upload).transpose())
            .collect()
    }
}
