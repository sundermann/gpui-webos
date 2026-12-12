//! Board rules, CPU strategy and navigation, independent of GPUI.

pub const COLUMNS: usize = 7;
pub const ROWS: usize = 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Player {
    Gold,
    Mint,
}

impl Player {
    fn other(self) -> Self {
        match self {
            Self::Gold => Self::Mint,
            Self::Mint => Self::Gold,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    Playing(Player),
    Won(Player, [(usize, usize); 4]),
    Draw,
}

#[derive(Clone, Copy)]
pub struct Round {
    // Columns run from left to right, with row zero at the top like the display.
    pub columns: [[Option<Player>; ROWS]; COLUMNS],
    pub turn: Turn,
}

impl Default for Round {
    fn default() -> Self {
        Self {
            columns: [[None; ROWS]; COLUMNS],
            turn: Turn::Playing(Player::Gold),
        }
    }
}

impl Round {
    pub fn landing(&self, column: usize) -> Option<usize> {
        self.columns[column].iter().rposition(Option::is_none)
    }

    fn play(&mut self, column: usize) {
        let (Turn::Playing(player), Some(row)) = (self.turn, self.landing(column)) else {
            return;
        };
        self.columns[column][row] = Some(player);

        // Only lines through the new disc can have become wins.
        let inside = |x, y| (0..COLUMNS as i32).contains(&x) && (0..ROWS as i32).contains(&y);
        for (dx, dy) in [(1, 0), (0, 1), (1, 1), (1, -1)] {
            for start in -3..=0 {
                let x = column as i32 + start * dx;
                let y = row as i32 + start * dy;
                if !inside(x, y) || !inside(x + 3 * dx, y + 3 * dy) {
                    continue;
                }
                let line = [0, 1, 2, 3].map(|i| ((x + i * dx) as usize, (y + i * dy) as usize));
                if line
                    .iter()
                    .all(|&(x, y)| self.columns[x][y] == Some(player))
                {
                    self.turn = Turn::Won(player, line);
                    return;
                }
            }
        }
        self.turn = if self.columns.iter().all(|c| c[0].is_some()) {
            Turn::Draw
        } else {
            Turn::Playing(player.other())
        };
    }

    fn moves(&self) -> impl Iterator<Item = (usize, Self)> {
        (0..COLUMNS)
            .filter(|&x| self.landing(x).is_some())
            .map(|x| {
                let mut next = *self;
                next.play(x);
                (x, next)
            })
    }

    // Take a win, avoid giving one away on the next turn, then favor the middle.
    fn computer_column(&self) -> Option<usize> {
        self.moves()
            .max_by_key(|&(x, next)| {
                let wins = matches!(next.turn, Turn::Won(..));
                let loses = !wins
                    && next
                        .moves()
                        .any(|(_, reply)| matches!(reply.turn, Turn::Won(..)));
                (wins, !loses, std::cmp::Reverse(x.abs_diff(COLUMNS / 2)))
            })
            .map(|(x, _)| x)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Solo,
    TwoPlayers,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Resume,
    Restart,
    SwitchMode,
}

pub const CHOICES: [Choice; 3] = [Choice::Resume, Choice::Restart, Choice::SwitchMode];

pub struct Game {
    pub round: Round,
    pub mode: Mode,
    pub wins: [u32; 2],
    pub menu: Option<usize>,
    pub column: usize,
}

impl Game {
    pub fn new() -> Self {
        Self {
            round: Round::default(),
            mode: Mode::Solo,
            wins: [0; 2],
            menu: None,
            column: COLUMNS / 2,
        }
    }

    pub fn computer_turn(&self) -> bool {
        self.menu.is_none()
            && self.mode == Mode::Solo
            && self.round.turn == Turn::Playing(Player::Mint)
    }

    fn play(&mut self, column: usize) {
        self.round.play(column);
        if let Turn::Won(winner, _) = self.round.turn {
            self.wins[winner as usize] += 1;
        }
    }

    pub fn computer_move(&mut self) {
        if self.computer_turn()
            && let Some(column) = self.round.computer_column()
        {
            self.play(column);
        }
    }

    pub fn choose(&mut self, choice: Choice) {
        self.menu = None;
        if choice == Choice::SwitchMode {
            self.mode = match self.mode {
                Mode::Solo => Mode::TwoPlayers,
                Mode::TwoPlayers => Mode::Solo,
            };
            self.wins = [0; 2];
        }
        if choice != Choice::Resume {
            self.round = Round::default();
            self.column = COLUMNS / 2;
        }
    }

    // Only handled keys refresh the view and schedule a CPU reply.
    // Leave Back unhandled outside the menu so webOS can close the window.
    pub fn key(&mut self, key: &str, held: bool) -> bool {
        if held && matches!(key, "enter" | "space" | "escape") {
            return false;
        }
        if let Some(selected) = self.menu {
            match key {
                "up" => self.menu = Some((selected + CHOICES.len() - 1) % CHOICES.len()),
                "down" => self.menu = Some((selected + 1) % CHOICES.len()),
                "enter" | "space" => self.choose(CHOICES[selected]),
                "escape" => self.menu = None,
                _ => return false,
            }
        } else if matches!(key, "up" | "down") {
            self.menu = Some(0);
        } else if self.computer_turn() {
            return false;
        } else if !matches!(self.round.turn, Turn::Playing(_)) {
            if !matches!(key, "enter" | "space") {
                return false;
            }
            self.choose(Choice::Restart);
        } else {
            match key {
                "left" => self.column = (self.column + COLUMNS - 1) % COLUMNS,
                "right" => self.column = (self.column + 1) % COLUMNS,
                "enter" | "space" => self.play(self.column),
                _ => return false,
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn play(columns: &[usize]) -> Round {
        let mut round = Round::default();
        for &column in columns {
            round.play(column);
        }
        round
    }

    #[test]
    fn highlights_four_in_every_direction() {
        let diagonal = [0, 1, 1, 2, 4, 2, 2, 3, 5, 3, 3, 6, 3];
        for (columns, line) in [
            (&[0, 6, 1, 6, 3, 6, 2][..], [(0, 5), (1, 5), (2, 5), (3, 5)]),
            (&[6, 0, 6, 0, 6, 0, 6], [(6, 2), (6, 3), (6, 4), (6, 5)]),
            (&diagonal, [(0, 5), (1, 4), (2, 3), (3, 2)]),
            (&diagonal.map(|x| 6 - x), [(3, 2), (4, 3), (5, 4), (6, 5)]),
        ] {
            assert_eq!(play(columns).turn, Turn::Won(Player::Gold, line));
        }
    }

    #[test]
    fn full_column_keeps_turn_and_last_space_can_draw() {
        let mut round = play(&[0; ROWS]);
        let before = round.columns;
        round.play(0);
        assert_eq!(round.columns, before);
        assert_eq!(round.turn, Turn::Playing(Player::Gold));

        // Alternate two-disc stripes so the diagonals also change color.
        let mut draw = play(&[2; ROWS]);
        for x in [3, 6, 0, 1, 4, 5] {
            for _ in 0..if x == 6 { ROWS - 1 } else { ROWS } {
                draw.play(x);
            }
        }
        assert_eq!(draw.turn, Turn::Playing(Player::Mint));
        draw.play(6);
        assert_eq!(draw.turn, Turn::Draw);
    }

    #[test]
    fn computer_blocks_threats_and_takes_wins_first() {
        assert_eq!(play(&[0, 3, 0, 3, 0]).computer_column(), Some(0));
        assert_eq!(play(&[0, 6, 0, 6, 0, 6, 3]).computer_column(), Some(6));
    }

    #[test]
    fn remote_and_menu_pause_the_computer_and_ignore_held_ok() {
        let mut game = Game::new();
        for key in ["left", "enter", "down"] {
            assert!(game.key(key, false));
        }
        game.computer_move();
        assert_eq!(game.round.turn, Turn::Playing(Player::Mint));
        assert!(game.key("escape", false));
        assert!(!game.key("escape", false));
        game.computer_move();
        assert!(!game.key("enter", true));
        assert_eq!(game.round.turn, Turn::Playing(Player::Gold));
        assert_eq!(game.round.columns[2][5], Some(Player::Gold));
        assert_eq!(game.round.columns[3][5], Some(Player::Mint));
    }

    #[test]
    fn rematch_keeps_score_and_switching_modes_resets_it() {
        let mut game = Game::new();
        for key in ["down", "up", "enter"] {
            game.key(key, false);
        }
        assert_eq!(game.mode, Mode::TwoPlayers);
        for x in [0, 1, 0, 1, 0, 1, 0] {
            game.column = x;
            game.key("enter", false);
        }
        assert_eq!(game.wins, [1, 0]);
        game.key("enter", false);
        assert_eq!(game.round.columns, [[None; ROWS]; COLUMNS]);
        assert_eq!(game.wins, [1, 0]);
        game.choose(Choice::SwitchMode);
        assert_eq!(game.wins, [0, 0]);
    }
}
