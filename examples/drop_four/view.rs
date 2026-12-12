use std::time::Duration;

use gpui_webos::gpui::{
    Animation, AnimationExt, Background, BoxShadow, Context, Div, FontWeight, KeyDownEvent, Pixels,
    Window, div, linear_color_stop, linear_gradient, prelude::*, px, rgb, rgba,
};

use crate::{
    DropFour,
    art::{BOT, CAT, DOWN, DROP, FOUR, LEFT, RIGHT, sprite, stars},
    game::{CHOICES, COLUMNS, Choice, Game, Mode, Player, ROWS, Turn},
};

const WHITE: u32 = 0xfff9f2;
const INK: u32 = 0x14132f;
const CELL: f32 = 76.;

fn gradient(top: u32, bottom: u32) -> Background {
    linear_gradient(
        180.,
        linear_color_stop(rgb(top), 0.),
        linear_color_stop(rgb(bottom), 1.),
    )
}

fn centered() -> Div {
    div().flex().items_center().justify_center()
}

fn label(text: impl IntoElement, size: Pixels, color: u32) -> Div {
    div()
        .text_size(size)
        .line_height(size * 1.25)
        .text_color(rgb(color))
        .child(text)
}

fn title(u: Pixels) -> Div {
    centered()
        .gap(u * 24.)
        .children(
            [(DROP, Player::Gold), (FOUR, Player::Mint)].map(|(word, player)| {
                div()
                    .relative()
                    .child(div().absolute().top(u * 5.).child(sprite(
                        word,
                        u * 7.,
                        player.shade(),
                        0,
                    )))
                    .child(sprite(word, u * 7., player.color(), 0))
            }),
        )
}

fn score(game: &Game, player: Player, u: Pixels) -> Div {
    let name = match (game.mode, player) {
        (Mode::Solo, Player::Gold) => "You",
        (Mode::Solo, Player::Mint) => "CPU",
        (Mode::TwoPlayers, Player::Gold) => "Player 1",
        (Mode::TwoPlayers, Player::Mint) => "Player 2",
    };
    let wins = game.wins[player as usize];
    let status = match game.round.turn {
        Turn::Won(winner, _) if player == winner => Some("Winner!"),
        Turn::Draw => Some("Draw"),
        Turn::Playing(turn) if player == turn => Some(if game.computer_turn() {
            "Thinking..."
        } else if game.round.landing(game.column).is_none() {
            "Column full"
        } else {
            "Your turn"
        }),
        _ => None,
    };
    let art = if player == Player::Gold { CAT } else { BOT };
    centered()
        .flex_col()
        .w(u * 320.)
        .gap(u * 12.)
        .child(sprite(art, u * 8., player.color(), player.shade()))
        .child(label(name, u * 34., player.color()))
        .child(label(
            if wins == 1 {
                "1 win".to_owned()
            } else {
                format!("{wins} wins")
            },
            u * 23.,
            WHITE,
        ))
        .child(
            centered()
                .mt(u * 12.)
                .h(u * 46.)
                .when_some(status, |badge, text| {
                    badge
                        .px(u * 24.)
                        .bg(rgb(player.color()))
                        .rounded(u * 23.)
                        .child(label(text, u * 22., INK))
                }),
        )
}

fn disc(player: Player, u: Pixels) -> Div {
    let marking = match player {
        Player::Gold => div()
            .size(u * 24.)
            .rounded_full()
            .border(u * 5.)
            .border_color(rgb(player.shade())),
        Player::Mint => div().size(u * 18.).rounded(u * 4.).bg(rgb(player.shade())),
    };
    centered()
        .size(u * 56.)
        .rounded_full()
        .bg(rgb(player.shade()))
        .child(
            centered()
                .size(u * 54.)
                .mb(u * 4.)
                .rounded_full()
                .bg(rgb(player.color()))
                .border_t(u * 3.)
                .border_color(rgba(0xffffff85))
                .child(marking),
        )
}

impl DropFour {
    fn column(&self, x: usize, u: Pixels, cx: &Context<Self>) -> impl IntoElement {
        let game = &self.game;
        let round = &game.round;
        let interactive =
            game.menu.is_none() && !game.computer_turn() && matches!(round.turn, Turn::Playing(_));
        let selected = match round.turn {
            Turn::Playing(player) if game.column == x && interactive => Some(player),
            _ => None,
        };
        let row = round.landing(x);
        let cell = u * CELL;
        let mut column = div()
            .relative()
            .flex()
            .flex_col()
            .w(cell)
            .h(cell * ROWS as f32)
            .id(("column", x))
            .when_some(selected, |column, player| {
                let color = if row.is_some() {
                    player.color()
                } else {
                    0xff767d
                };
                column.bg(rgb(color).alpha(0.19)).rounded(u * 18.).child(
                    div().absolute().top(u * -44.).left(u * 20.5).child(sprite(
                        DOWN,
                        u * 5.,
                        color,
                        0,
                    )),
                )
            });
        for (y, occupant) in round.columns[x].iter().enumerate() {
            let winning = matches!(round.turn, Turn::Won(_, line) if line.contains(&(x, y)));
            let preview = selected.filter(|_| row == Some(y));
            column = column.child(
                centered().size(cell).child(
                    centered()
                        .size(u * 64.)
                        .rounded_full()
                        .bg(rgb(0x17153a))
                        .border_t(u * 5.)
                        .border_color(rgb(0x0b0b26))
                        .when(winning, |hole| hole.border(u * 4.).border_color(rgb(WHITE)))
                        .when_some(preview, |hole, player| {
                            hole.child(
                                centered()
                                    .size(u * 52.)
                                    .rounded_full()
                                    .bg(rgb(player.color()).alpha(0.18))
                                    .border(u * 3.)
                                    .border_color(rgb(player.color())),
                            )
                        }),
                ),
            );
            if let Some(player) = occupant {
                let distance = cell * (y + 1) as f32;
                column = column.child(
                    disc(*player, u)
                        .absolute()
                        .left(u * 10.)
                        .when(matches!(round.turn, Turn::Won(..)) && !winning, |d| {
                            d.opacity(0.45)
                        })
                        .with_animation(
                            ("disc", y),
                            Animation::new(Duration::from_millis(240)),
                            move |d, t| d.top(distance * (t * t) - u * 64.),
                        ),
                );
            }
        }
        column.when(interactive, |column| {
            column
                .on_mouse_move(cx.listener(move |view, _, _, cx| {
                    if view.game.column != x {
                        view.game.column = x;
                        cx.notify();
                    }
                }))
                .on_click(cx.listener(move |view, _, _, cx| {
                    view.game.column = x;
                    view.press("enter", false, cx);
                }))
        })
    }

    fn board(&self, u: Pixels, cx: &Context<Self>) -> Div {
        div()
            .flex()
            .p(u * 13.)
            .rounded(u * 28.)
            .bg(gradient(0x6357c6, 0x413b9b))
            .border(u * 3.)
            .border_color(rgb(0x8c81ea))
            .shadow(vec![BoxShadow::new(px(0.), u * 9., rgb(0x2a246a).into())])
            .children((0..COLUMNS).map(|x| self.column(x, u, cx)))
    }

    fn controls(&self, u: Pixels, cx: &Context<Self>) -> Div {
        let keycap = || {
            centered()
                .h(u * 40.)
                .min_w(u * 42.)
                .px(u * 10.)
                .bg(rgb(0x34315e))
                .border(u * 2.)
                .border_color(rgb(0x7772aa))
                .rounded(u * 10.)
        };
        let button = |key: &'static str| {
            centered()
                .id(key)
                .gap(u * 12.)
                .rounded(u * 10.)
                .hover(|style| style.bg(rgb(0x5b51a4)))
                .on_click(cx.listener(move |view, _, _, cx| view.press(key, false, cx)))
        };
        let playing = matches!(self.game.round.turn, Turn::Playing(_));
        let action = if playing { "Drop" } else { "Play again" };
        centered()
            .gap(u * 44.)
            .when(playing, |bar| {
                bar.child(
                    centered()
                        .gap(u * 8.)
                        .child(button("left").child(keycap().child(sprite(LEFT, u * 3., WHITE, 0))))
                        .child(button("right").child(keycap().child(sprite(
                            RIGHT,
                            u * 3.,
                            WHITE,
                            0,
                        ))))
                        .child(label("Move", u * 22., WHITE).ml(u * 4.)),
                )
            })
            .child(
                button("enter")
                    .child(keycap().child(label("OK", u * 21., WHITE)))
                    .child(label(action, u * 22., WHITE)),
            )
            .child(
                button("down")
                    .child(keycap().child(sprite(DOWN, u * 3., WHITE, 0)))
                    .child(label("Options", u * 22., WHITE)),
            )
    }

    fn menu(&self, selected: usize, u: Pixels, cx: &Context<Self>) -> impl IntoElement {
        let choices = CHOICES.into_iter().enumerate().map(|(i, choice)| {
            let text = match choice {
                Choice::Resume => "Back to board",
                Choice::Restart => "Restart round",
                Choice::SwitchMode if self.game.mode == Mode::Solo => "Play with a friend",
                Choice::SwitchMode => "Play against CPU",
            };
            centered()
                .id(("choice", i))
                .w_full()
                .h(u * 64.)
                .rounded(u * 14.)
                .bg(rgb(0x37316d))
                .when(i == selected, |button| button.bg(rgb(Player::Gold.color())))
                .child(label(
                    text,
                    u * 25.,
                    if i == selected { INK } else { WHITE },
                ))
                .on_mouse_move(cx.listener(move |view, _, _, cx| {
                    if view.game.menu != Some(i) {
                        view.game.menu = Some(i);
                        cx.notify();
                    }
                }))
                .on_click(cx.listener(move |view, _, _, cx| {
                    view.game.choose(choice);
                    view.changed(cx);
                }))
        });
        centered()
            .absolute()
            .size_full()
            .occlude()
            .bg(rgba(0x09071acc))
            .child(
                centered()
                    .flex_col()
                    .w(u * 554.)
                    .p(u * 36.)
                    .gap(u * 14.)
                    .rounded(u * 30.)
                    .bg(rgb(0x211e4c))
                    .border(u * 3.)
                    .border_color(rgb(0x7d70cd))
                    .child(label("Options", u * 36., WHITE))
                    .child(
                        label("Line up four discs in any direction.", u * 23., 0xd8d3ff)
                            .mb(u * 12.),
                    )
                    .children(choices),
            )
    }

    fn press(&mut self, key: &str, held: bool, cx: &mut Context<Self>) {
        if self.game.key(key, held) {
            self.changed(cx);
            cx.stop_propagation();
        }
    }
}

impl Render for DropFour {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Fit a 16:9 stage, including the safe margins, inside the actual viewport.
        let viewport = window.viewport_size();
        let u = (viewport.width / 1280.).min(viewport.height / 720.);
        centered()
            .size_full()
            .bg(gradient(0x100e29, 0x251d50))
            .font_weight(FontWeight::BOLD)
            .when_some(self.font.clone(), |root, family| root.font_family(family))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|view, event: &KeyDownEvent, _, cx| {
                view.press(&event.keystroke.key, event.is_held, cx);
            }))
            .child(
                centered()
                    .relative()
                    .flex_col()
                    .w(u * 1280.)
                    .h(u * 720.)
                    .child(stars(u))
                    .child(title(u))
                    .child(
                        centered()
                            .my(u * 42.)
                            .child(score(&self.game, Player::Gold, u))
                            .child(self.board(u, cx))
                            .child(score(&self.game, Player::Mint, u)),
                    )
                    .child(self.controls(u, cx)),
            )
            .when_some(self.game.menu, |root, selected| {
                root.child(self.menu(selected, u, cx))
            })
    }
}
