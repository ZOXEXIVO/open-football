/// Assign simultaneous shirts to distinct players. An earlier assignment can move
/// to another eligible shirt when that lets the side cover one more position.
pub(crate) struct ShirtAssignments {
    pub players: Vec<Option<usize>>,
}

impl ShirtAssignments {
    pub fn new(players: usize) -> Self {
        Self {
            players: vec![None; players],
        }
    }

    pub fn fill(&mut self, slot: usize, eligible: impl Fn(usize, usize) -> bool) -> bool {
        let mut visited = vec![false; self.players.len()];
        self.assign(slot, &eligible, &mut visited)
    }

    fn assign(
        &mut self,
        slot: usize,
        eligible: &impl Fn(usize, usize) -> bool,
        visited: &mut [bool],
    ) -> bool {
        for player in 0..self.players.len() {
            if visited[player] || !eligible(slot, player) {
                continue;
            }
            visited[player] = true;
            if self.players[player].is_none_or(|previous| self.assign(previous, eligible, visited))
            {
                self.players[player] = Some(slot);
                return true;
            }
        }
        false
    }
}
