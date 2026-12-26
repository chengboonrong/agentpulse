//! Sprint runner and agent cat appearance settings.

use agentpulse_animation::{COATS, Coat, EYES, GROUPS, SprintRunner};
use gpui::{ClickEvent, Stateful, Toggled, WeakEntity};

use super::settings::{button, on_hub};
use super::*;

const PREVIEW_SCALE: f32 = 4.;
const SWATCH_SCALE: f32 = 2.;
/// The 64-point cat plus padding, and room for a two-line localized name.
const SWATCH_W: f32 = 112.;
const EYE_DOT: f32 = 12.;

impl AppView {
    pub(super) fn appearance_screen(&self, t: Theme, this: WeakEntity<Self>) -> impl IntoElement {
        let agent = self.cats_agent;
        let look = self.settings.looks().get(agent);
        let eyes_text = look.eye.map_or_else(
            || rust_i18n::t!("cats.own_eyes").to_string(),
            |e| rust_i18n::t!("cats.named_eyes", colour = eye_name(e.name)).to_string(),
        );
        div()
            .id("appearance")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .px(px(CONTENT_PAD))
            .pt(px(sp::M))
            .pb(px(sp::XL))
            .flex()
            .flex_col()
            .child(heading(rust_i18n::t!("appearance.title").to_string()))
            .child(self.sprint_runner_card(look, t))
            .child(
                section_label(rust_i18n::t!("appearance.agent_cats").to_string(), t).mt(px(sp::XL)),
            )
            .child(secondary(&rust_i18n::t!("cats.note"), t).mt(px(sp::XS)))
            .child(
                div()
                    .mt(px(sp::XL))
                    .flex()
                    .child(agent_switch(agent, t, &this)),
            )
            .child(
                div()
                    .id("preview")
                    .role(Role::Image)
                    .aria_label(
                        rust_i18n::t!(
                            "cats.preview",
                            agent = agent.label(),
                            coat = coat_name(look.coat),
                            eyes = eyes_text.to_lowercase()
                        )
                        .to_string(),
                    )
                    .mt(px(sp::L))
                    .p(px(sp::L))
                    .rounded(px(CELL_RADIUS))
                    .bg(rgb(t.card))
                    .border_1()
                    .border_color(rgb(t.keyline))
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(sp::XL))
                    .child(
                        // The agent's profile stage, sitting and running over the sky gradient.
                        div().relative().child(sky_backdrop(t, 18.)).child(
                            div()
                                .relative()
                                .flex()
                                .items_end()
                                .gap(px(sp::L))
                                .px(px(sp::XL))
                                .pt(px(sp::L))
                                .pb(px(sp::M))
                                .children(self.preview[..2].iter().map(|a| {
                                    div().ml(px(-cat_overhang(PREVIEW_SCALE))).child(cat(
                                        a.sprite(),
                                        look,
                                        PREVIEW_SCALE,
                                    ))
                                })),
                        ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(sp::XS))
                            .child(
                                div()
                                    .text_size(px(ty::FIGURE))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(coat_name(look.coat)),
                            )
                            .child(
                                div().text_color(rgb(t.muted)).child(
                                    rust_i18n::t!(
                                        "cats.description",
                                        agent = agent.label(),
                                        group = group_name(look.coat.group),
                                        eyes = eyes_text
                                    )
                                    .to_string(),
                                ),
                            ),
                    ),
            )
            .child(section_label(rust_i18n::t!("cats.eyes").to_string(), t).mt(px(sp::GROUP)))
            .child(eyes(agent, look, t, &this).mt(px(sp::S)))
            .children(GROUPS.iter().enumerate().map(|(i, &group)| {
                div()
                    .mt(px(if i == 0 { sp::GROUP } else { sp::M }))
                    .flex()
                    .flex_col()
                    .gap(px(sp::S))
                    .child(div().font_weight(FontWeight::BOLD).child(group_name(group)))
                    .child(
                        div()
                            .id(group)
                            .role(Role::RadioGroup)
                            .aria_label(group_name(group))
                            .flex()
                            .flex_wrap()
                            .gap(px(sp::S))
                            .children(
                                COATS
                                    .iter()
                                    .enumerate()
                                    .filter(|(_, c)| c.group == group)
                                    .map(|(i, c)| swatch(i, c, agent, look, t, &this)),
                            ),
                    )
            }))
    }

    fn sprint_runner_card(&self, cat_look: Look, t: Theme) -> Div {
        let animation = self.settings.animation();
        let runner = animation.sprint_runner;
        let selected_colour = runner.colour(animation.runner_colours.get(runner));
        let look = animation.look_for(runner, cat_look);
        let (sprite, _) = self.preview[2].sprite_with_runner(runner);
        let runner_label = rust_i18n::t!("settings.sprint_runner").to_string();
        let colours_label = rust_i18n::t!("appearance.runner_colour").to_string();

        div()
            .mt(px(sp::L))
            .p(px(sp::L))
            .rounded(px(CELL_RADIUS))
            .bg(rgb(t.card))
            .border_1()
            .border_color(rgb(t.keyline))
            .flex()
            .flex_col()
            .gap(px(sp::S))
            .child(section_label(runner_label.clone(), t))
            .child(secondary(&rust_i18n::t!("appearance.sprint_note"), t))
            .child(
                div()
                    .id("sprint-runner")
                    .role(Role::RadioGroup)
                    .aria_label(runner_label)
                    .flex()
                    .flex_wrap()
                    .gap(px(sp::XS))
                    .children(SprintRunner::ALL.into_iter().map(|option| {
                        let key = format!("settings.runner_{}", option.id());
                        let label = rust_i18n::t!(&key).to_string();
                        runner_button("runner", option as usize, &label, option == runner, t)
                            .on_click(on_hub(&self.hub, move |h, cx| {
                                h.set_sprint_runner(option, cx)
                            }))
                    })),
            )
            .child(
                div()
                    .mt(px(sp::XS))
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(sp::L))
                    .child(
                        div()
                            .id("runner-preview")
                            .role(Role::Image)
                            .aria_label(rust_i18n::t!("appearance.sprint_preview").to_string())
                            .p(px(sp::M))
                            .rounded(px(12.))
                            .bg(rgb(t.stage(self.cats_agent)))
                            .child(cat(sprite, look, PREVIEW_SCALE)),
                    )
                    .children(selected_colour.map(|selected| {
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(sp::XS))
                            .child(
                                div()
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(colours_label.clone()),
                            )
                            .child(
                                div()
                                    .id("runner-colours")
                                    .role(Role::RadioGroup)
                                    .aria_label(colours_label)
                                    .flex()
                                    .flex_wrap()
                                    .gap(px(sp::XS))
                                    .children(runner.colours().iter().enumerate().map(
                                        |(i, colour)| {
                                            let key = format!("appearance.colour_{}", colour.id);
                                            let label = rust_i18n::t!(&key).to_string();
                                            let paint = colour.look().palette().body;
                                            runner_button(
                                                "runner-colour",
                                                i,
                                                &label,
                                                colour.id == selected.id,
                                                t,
                                            )
                                            .gap(px(sp::XS))
                                            .child(
                                                div()
                                                    .size(px(EYE_DOT))
                                                    .rounded_full()
                                                    .bg(rgba(paint))
                                                    .border_1()
                                                    .border_color(rgb(t.border)),
                                            )
                                            .on_click(
                                                on_hub(&self.hub, move |h, cx| {
                                                    h.set_runner_colour(runner, colour.id, cx)
                                                }),
                                            )
                                        },
                                    )),
                            )
                    })),
            )
    }
}

pub(super) fn runner_button(
    group: &'static str,
    id: usize,
    label: &str,
    on: bool,
    t: Theme,
) -> Stateful<Div> {
    button((group, id), label, t)
        .flex()
        .items_center()
        .role(Role::RadioButton)
        .aria_toggled(toggled(on))
        .when(on, |d| d.bg(rgb(t.selected)).font_weight(FontWeight::BOLD))
}

/// Applies `look` to `agent`'s cat and saves it.
fn choose(
    this: &WeakEntity<AppView>,
    agent: Provider,
    look: Look,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    let this = this.clone();
    move |_, _, cx| {
        this.update(cx, |v, cx| {
            v.settings.set(agent, look);
            cx.notify();
        })
        .ok();
    }
}

pub(super) fn toggled(on: bool) -> Toggled {
    if on { Toggled::True } else { Toggled::False }
}

fn agent_switch(agent: Provider, t: Theme, this: &WeakEntity<AppView>) -> Stateful<Div> {
    div()
        .id("agents")
        .role(Role::TabList)
        .aria_label(rust_i18n::t!("cats.agent").to_string())
        .flex()
        .gap(px(sp::XS))
        .p(px(3.))
        .rounded(px(10.))
        .bg(rgb(t.chrome))
        .border_1()
        .border_color(rgb(t.border))
        .children(Provider::ALL.map(|a| {
            let this = this.clone();
            div()
                .id(a.as_str())
                .role(Role::Tab)
                .aria_label(a.label())
                .aria_selected(a == agent)
                .px(px(sp::M))
                .py(px(sp::XS))
                .rounded(px(8.))
                .with_focus_ring(t)
                .when(a == agent, |d| {
                    d.bg(rgb(t.card)).font_weight(FontWeight::BOLD)
                })
                .child(a.label())
                .on_click(move |_, _, cx| {
                    this.update(cx, |v, cx| {
                        v.cats_agent = a;
                        cx.notify();
                    })
                    .ok();
                })
        }))
}

/// "Coat's own" and the seven eye colours.
fn eyes(agent: Provider, look: Look, t: Theme, this: &WeakEntity<AppView>) -> Stateful<Div> {
    let own = (
        None,
        rust_i18n::t!("cats.own").to_string(),
        look.coat.palette.eye,
    );
    let options =
        std::iter::once(own).chain(EYES.iter().map(|e| (Some(e), eye_name(e.name), e.color)));
    div()
        .id("eyes")
        .role(Role::RadioGroup)
        .aria_label(rust_i18n::t!("cats.eye_colour").to_string())
        .flex()
        .flex_wrap()
        .gap(px(sp::S))
        .children(options.enumerate().map(|(i, (eye, name, color))| {
            let on = look.eye == eye;
            div()
                .id(("eye", i))
                .role(Role::RadioButton)
                .aria_label(name.clone())
                .aria_toggled(toggled(on))
                .flex()
                .items_center()
                .gap(px(sp::XS))
                .px(px(sp::S))
                .py(px(sp::XS))
                .rounded_full()
                .with_focus_ring(t)
                .border_color(rgb(if on { t.text } else { t.keyline }))
                .bg(rgb(t.card))
                .when(on, |d| d.font_weight(FontWeight::BOLD))
                .hover(|s| s.bg(rgb(t.surface)))
                .text_size(px(ty::LABEL))
                .child(
                    div()
                        .size(px(EYE_DOT))
                        .rounded_full()
                        .bg(rgba(color))
                        .border_1()
                        .border_color(rgb(t.border)),
                )
                .child(name)
                .on_click(choose(this, agent, Look { eye, ..look }))
        }))
}

/// One coat as a small roster cell: its sitting cat, in the eye colour
/// currently chosen, on the agent's stage.
fn swatch(
    i: usize,
    coat: &'static Coat,
    agent: Provider,
    look: Look,
    t: Theme,
    this: &WeakEntity<AppView>,
) -> Stateful<Div> {
    let on = std::ptr::eq(look.coat, coat);
    let shown = Look { coat, ..look };
    let name = coat_name(coat);
    div()
        .id(("coat", i))
        .role(Role::RadioButton)
        .aria_label(name.clone())
        .aria_toggled(toggled(on))
        .w(px(SWATCH_W))
        .flex()
        .flex_col()
        .items_center()
        .gap(px(sp::XS))
        .p(px(6.))
        .rounded(px(14.))
        .with_focus_ring(t)
        .bg(rgb(t.card))
        .border_color(rgb(if on { t.text } else { t.keyline }))
        .hover(|s| s.bg(rgb(t.surface)))
        .child(
            div()
                .w_full()
                .h(px(48.))
                .rounded(px(10.))
                .bg(rgb(t.stage(agent)))
                .flex()
                .items_end()
                .justify_center()
                .pb(px(6.))
                .child(div().ml(px(-cat_overhang(SWATCH_SCALE))).child(cat(
                    &frames(CatState::Sitting)[0],
                    shown,
                    SWATCH_SCALE,
                ))),
        )
        .child(
            div()
                .w_full()
                .text_center()
                .text_size(px(ty::LABEL))
                .when(on, |d| d.font_weight(FontWeight::BOLD))
                .child(name),
        )
        .on_click(choose(this, agent, shown))
}

fn group_name(group: &str) -> String {
    match group {
        "Classic coats" => rust_i18n::t!("cats.group_0").to_string(),
        "Tabbies" => rust_i18n::t!("cats.group_1").to_string(),
        "White markings" => rust_i18n::t!("cats.group_2").to_string(),
        "Tortoiseshell and calico" => rust_i18n::t!("cats.group_3").to_string(),
        "Colourpoints" => rust_i18n::t!("cats.group_4").to_string(),
        "Spotted and ticked" => rust_i18n::t!("cats.group_5").to_string(),
        "Fantasy" => rust_i18n::t!("cats.group_6").to_string(),
        _ => group.to_string(),
    }
}
fn coat_name(coat: &Coat) -> String {
    let key = format!("cats.coat_{}", coat.id.replace('-', "_"));
    let translated = rust_i18n::t!(&key);
    if translated.as_ref() == key {
        coat.name.to_string()
    } else {
        translated.to_string()
    }
}

fn eye_name(name: &str) -> String {
    match name {
        "Green" => rust_i18n::t!("cats.eye_green").to_string(),
        "Gold" => rust_i18n::t!("cats.eye_gold").to_string(),
        "Amber" => rust_i18n::t!("cats.eye_amber").to_string(),
        "Copper" => rust_i18n::t!("cats.eye_copper").to_string(),
        "Blue" => rust_i18n::t!("cats.eye_blue").to_string(),
        "Hazel" => rust_i18n::t!("cats.eye_hazel").to_string(),
        "Dark" => rust_i18n::t!("cats.eye_dark").to_string(),
        _ => name.to_string(),
    }
}
