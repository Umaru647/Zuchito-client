use freya::prelude::*;
use freya::router::RouterContext;
use zuchito_common::constants::DISCORD_URL;
use zuchito_content::packages::ContentType;
use zuchito_core::clusters::Cluster;

use crate::components::{
    ART_PREVIEW_EDGE, ClusterContextMenu, ClusterMenuTarget, DynamicArt, Icon, IconType,
    holiday::{self, BG_DEEP, BG_SOFT, FROST, GOLD, MINT, RED, WHITE, HolidayButton, badge},
    use_home_stack,
};
use crate::hooks::{
    cluster_content_items, settled_or_loading, use_active_cluster_id, use_cluster_content,
    use_clusters, use_dispatch, use_game_snapshot, use_launcher,
};
use crate::i18n::{t, tf};
use crate::routes::Route;
use crate::theme;
use crate::updater;
use crate::utils::sort_clusters_for_home;
use crate::view::app::{CreateInstanceModal, folder_in_use, launch_button_state, launch_syncing};

const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
const HERO_HEIGHT_WIDE: f32 = 264.;
const HERO_HEIGHT_COMPACT: f32 = 176.;

#[derive(PartialEq)]
pub(crate) struct HolidayHome;

impl Component for HolidayHome {
    fn render(&self) -> impl IntoElement {
        let root_size = Platform::get().current_window().root_size;
        let (width, height) = {
            let size = root_size.read();
            (size.width, size.height)
        };
        // Keep the compact composition for narrow or short windows so the hero,
        // recents grid and quick-access cards never squeeze each other out.
        let compact = width < 1000. || height < 760.;
        let stack_wardrobe_buttons = !compact && width < 1240.;
        let hpad = if compact { 18. } else { 28. };
        let show_create = use_state(|| false);

        rect()
            .vertical()
            .width(Size::fill())
            .height(Size::fill())
            .content(Content::Flex)
            .background(holiday::backdrop_gradient())
            .overflow(Overflow::Clip)
            .padding(Gaps::new(
                if compact { 12. } else { 20. },
                hpad,
                if compact { 10. } else { 14. },
                hpad,
            ))
            .spacing(if compact { 12. } else { 16. })
            .child(HolidayHero { compact })
            .child(
                rect()
                    .horizontal()
                    .width(Size::fill())
                    .height(Size::flex(1.0))
                    .content(Content::Flex)
                    .spacing(if compact { 12. } else { 16. })
                    .child(RecentInstancesPanel {
                        compact,
                        show_create,
                    })
                    .child(QuickAccessPanel {
                        compact,
                        stack_wardrobe_buttons,
                    }),
            )
            .maybe_child(create_modal(show_create))
    }
}

fn create_modal(mut show_create: State<bool>) -> Option<Element> {
    show_create
        .read()
        .then(|| CreateInstanceModal::new(move |()| show_create.set(false)).into_element())
}

fn hero_pill(compact: bool, children: Vec<Element>) -> Element {
    rect()
        .horizontal()
        .height(Size::px(if compact { 22. } else { 26. }))
        .padding(Gaps::new_symmetric(
            if compact { 3. } else { 4. },
            if compact { 9. } else { 11. },
        ))
        .corner_radius(CornerRadius::new_all(999.))
        .background(holiday::glass_fill_soft())
        .border(
            Border::new()
                .fill(holiday::glass_border())
                .width(1.)
                .alignment(BorderAlignment::Inner),
        )
        .cross_align(Alignment::Center)
        .spacing(if compact { 4. } else { 5. })
        .children(children)
        .into_element()
}

#[derive(PartialEq)]
struct HolidayHero {
    compact: bool,
}

impl Component for HolidayHero {
    fn render(&self) -> impl IntoElement {
        let compact = self.compact;
        let clusters_query = use_clusters();
        let mut active_id = use_active_cluster_id();
        let game = use_game_snapshot();
        let launcher = use_launcher();
        let dispatch = use_dispatch();

        let sorted = sort_clusters_for_home(settled_or_loading(&clusters_query).unwrap_or_default());
        let active_unset = active_id.read().is_none();
        if active_unset
            && let Some(first) = sorted.first()
        {
            *active_id.write() = Some(first.id);
        }
        let active = active_id
            .read()
            .and_then(|id| sorted.iter().find(|cluster| cluster.id == id).cloned())
            .or_else(|| sorted.first().cloned());

        let content_cluster = active.as_ref().map(|cluster| cluster.id).unwrap_or(0);
        let content_query = use_cluster_content(content_cluster, ContentType::Mod);
        let active_mods = cluster_content_items(&content_query)
            .into_iter()
            .filter(|item| item.enabled)
            .count();

        let title = match &active {
            Some(cluster) if cluster.user_created => cluster.name.clone(),
            Some(cluster) => cluster.default_name(),
            None => "Zuchito Client".to_string(),
        };

        let syncing = active
            .as_ref()
            .is_some_and(|cluster| launch_syncing(&launcher, cluster.uses_bundles()));
        let (shared_dir_taken, launch_tooltip) = match &active {
            Some(cluster) => folder_in_use(&game, &sorted, cluster.id),
            None => (false, None),
        };
        let (state_label, state_enabled) = match &active {
            Some(cluster) => launch_button_state(&game, cluster.id, syncing, shared_dir_taken),
            None => (t("zuchito.holiday.hero.launch"), false),
        };
        let launch_enabled = active.is_some() && state_enabled;
        let launch_label = if state_label == t("zuchito.app.launch.launch") {
            t("zuchito.holiday.hero.launch")
        } else {
            state_label
        };
        let launch_cluster_id = active.as_ref().map(|cluster| cluster.id);
        let launch_tooltip = launch_tooltip.filter(|_| !launch_enabled);

        let art = match &active {
            Some(cluster) => DynamicArt::for_cluster(cluster).max_edge(ART_PREVIEW_EDGE),
            None => DynamicArt::fallback().max_edge(ART_PREVIEW_EDGE),
        };
        let hero_height = if compact {
            HERO_HEIGHT_COMPACT
        } else {
            HERO_HEIGHT_WIDE
        };

        let mut launch_button = HolidayButton::red()
            .enabled(launch_enabled)
            .font_size(theme::text_size(if compact { 12.5 } else { 15. }))
            .font_weight(FontWeight::BOLD)
            .padding(Gaps::new_symmetric(
                if compact { 8. } else { 11. },
                if compact { 18. } else { 24. },
            ))
            .spacing(7.)
            .corner_radius(CornerRadius::new_all(11.))
            .on_press(move |_| {
                if launch_enabled
                    && let Some(cluster_id) = launch_cluster_id
                {
                    dispatch.launch_cluster(cluster_id);
                }
            })
            .child(Icon::new(IconType::Play).size(if compact { 13. } else { 15. }))
            .text(launch_label);
        if let Some(tooltip) = launch_tooltip {
            launch_button = launch_button.tooltip(tooltip);
        }

        let settings_button = HolidayButton::glass()
            .font_size(theme::text_size(if compact { 12. } else { 14. }))
            .font_weight(FontWeight::SEMI_BOLD)
            .padding(Gaps::new_symmetric(
                if compact { 8. } else { 11. },
                if compact { 14. } else { 18. },
            ))
            .spacing(7.)
            .corner_radius(CornerRadius::new_all(11.))
            .on_press(|_| {
                let _ = RouterContext::get().push(Route::SettingsAppearance {});
            })
            .child(Icon::new(IconType::Settings04).size(if compact { 14. } else { 16. }))
            .text(t("zuchito.holiday.hero.settings"));

        let patch_notes_button = HolidayButton::glass()
            .font_size(theme::text_size(if compact { 12. } else { 14. }))
            .font_weight(FontWeight::SEMI_BOLD)
            .padding(Gaps::new_symmetric(
                if compact { 8. } else { 11. },
                if compact { 14. } else { 18. },
            ))
            .spacing(7.)
            .corner_radius(CornerRadius::new_all(11.))
            .on_press(|_| {
                let _ = RouterContext::get().push(Route::SettingsChangelog {});
            })
            .child(Icon::new(IconType::File02).size(if compact { 14. } else { 16. }))
            .text(t("zuchito.holiday.hero.patch_notes"));

        let version_pill = hero_pill(
            compact,
            vec![
                Icon::new(IconType::InfoCircle)
                    .size(if compact { 11. } else { 13. })
                    .color(GOLD)
                    .into_element(),
                label()
                    .text(format!("v{CURRENT_VERSION}"))
                    .font_size(theme::text_size(if compact { 10. } else { 11.5 }))
                    .font_weight(FontWeight::SEMI_BOLD)
                    .color(GOLD)
                    .into_element(),
            ],
        );
        let mods_pill = hero_pill(
            compact,
            vec![label()
                .text(tf("zuchito.holiday.hero.mods", &[&active_mods]))
                .font_size(theme::text_size(if compact { 10. } else { 11.5 }))
                .font_weight(FontWeight::SEMI_BOLD)
                .color(MINT)
                .into_element()],
        );
        let winter_pill = hero_pill(
            compact,
            vec![
                rect()
                    .width(Size::px(5.))
                    .height(Size::px(5.))
                    .corner_radius(CornerRadius::new_all(2.5))
                    .background(MINT)
                    .into_element(),
                label()
                    .text(t("zuchito.holiday.hero.winter_mode"))
                    .font_size(theme::text_size(if compact { 10. } else { 11.5 }))
                    .font_weight(FontWeight::SEMI_BOLD)
                    .color(FROST)
                    .into_element(),
            ],
        );

        rect()
            .width(Size::fill())
            .height(Size::px(hero_height))
            .content(Content::Flex)
            .corner_radius(CornerRadius::new_all(22.))
            .overflow(Overflow::Clip)
            .background(holiday::backdrop_gradient())
            .border(
                Border::new()
                    .fill(holiday::glass_border())
                    .width(1.)
                    .alignment(BorderAlignment::Inner),
            )
            .shadow(holiday::panel_shadow())
            .child(
                rect()
                    .position(Position::new_absolute().top(0.).left(0.))
                    .width(Size::fill())
                    .height(Size::fill())
                    .child(art),
            )
            .child(
                rect()
                    .position(Position::new_absolute().top(0.).left(0.))
                    .width(Size::fill())
                    .height(Size::fill())
                    .layer(Layer::Relative(5))
                    .background(
                        LinearGradient::new()
                            .angle(-90.)
                            .stop((Color::from_argb(0xe6, 0x0c, 0x11, 0x10), 0.))
                            .stop((Color::from_argb(0x99, 0x0c, 0x11, 0x10), 52.))
                            .stop((Color::from_argb(0x1a, 0x0c, 0x11, 0x10), 100.)),
                    ),
            )
            .child(
                rect()
                    .position(Position::new_absolute().top(0.).left(0.))
                    .width(Size::fill())
                    .height(Size::fill())
                    .layer(Layer::Relative(5))
                    .background(
                        LinearGradient::new()
                            .angle(0.)
                            .stop((Color::from_argb(0x00, 0x0c, 0x11, 0x10), 38.))
                            .stop((Color::from_argb(0xd9, 0x0c, 0x11, 0x10), 100.)),
                    ),
            )
            .child(
                rect()
                    .vertical()
                    .position(Position::new_absolute().top(0.).left(0.))
                    .width(Size::fill())
                    .height(Size::fill())
                    .layer(Layer::Relative(7))
                    .padding(Gaps::new(
                        if compact { 12. } else { 24. },
                        if compact { 18. } else { 28. },
                        if compact { 10. } else { 20. },
                        if compact { 18. } else { 28. },
                    ))
                    .spacing(if compact { 5. } else { 9. })
                    .main_align(Alignment::Center)
                    .cross_align(Alignment::Start)
                    .child(
                        label()
                            .text(title)
                            .width(Size::fill())
                            .max_lines(1)
                            .text_overflow(TextOverflow::Ellipsis)
                            .font_size(theme::text_size(if compact { 30. } else { 48. }))
                            .line_height(1.05)
                            .font_weight(FontWeight::BOLD)
                            .color(FROST),
                    )
                    .child(
                        rect()
                            .horizontal()
                            .cross_align(Alignment::Center)
                            .spacing(7.)
                            .child(
                                rect()
                                    .width(Size::px(6.))
                                    .height(Size::px(6.))
                                    .corner_radius(CornerRadius::new_all(3.))
                                    .background(MINT),
                            )
                            .child(
                                label()
                                    .text(t("zuchito.holiday.hero.subtitle"))
                                    .font_size(theme::text_size(if compact { 11. } else { 13. }))
                                    .font_weight(FontWeight::MEDIUM)
                                    .letter_spacing(0.3)
                                    .color(FROST.with_a(0xd9)),
                            ),
                    )
                    .child(
                        rect()
                            .horizontal()
                            .cross_align(Alignment::Center)
                            .spacing(if compact { 6. } else { 8. })
                            .margin(Gaps::new(if compact { 2. } else { 4. }, 0., 0., 0.))
                            .child(version_pill)
                            .child(mods_pill)
                            .child(winter_pill),
                    )
                    .child(
                        rect()
                            .horizontal()
                            .cross_align(Alignment::Center)
                            .spacing(if compact { 8. } else { 10. })
                            .margin(Gaps::new(if compact { 4. } else { 8. }, 0., 0., 0.))
                            .child(launch_button)
                            .child(settings_button)
                            .child(patch_notes_button),
                    ),
            )
    }
}

#[derive(PartialEq)]
struct RecentInstancesPanel {
    compact: bool,
    show_create: State<bool>,
}

enum RecentTile {
    Cluster { cluster: Cluster, latest: bool },
    AllVersions,
    NewInstance,
}

impl Component for RecentInstancesPanel {
    fn render(&self) -> impl IntoElement {
        let compact = self.compact;
        let clusters_query = use_clusters();
        let mut active_id = use_active_cluster_id();
        let stack = use_home_stack();
        let clusters = settled_or_loading(&clusters_query).unwrap_or_default();
        let sorted = sort_clusters_for_home(clusters);
        let active_unset = active_id.read().is_none();
        if active_unset
            && let Some(first) = sorted.first()
        {
            *active_id.write() = Some(first.id);
        }

        let columns = if compact { 2 } else { 3 };
        let capacity = columns * 2;
        let cluster_slots = capacity - 1;
        let mut tiles = sorted
            .iter()
            .take(cluster_slots)
            .enumerate()
            .map(|(index, cluster)| RecentTile::Cluster {
                cluster: cluster.clone(),
                latest: index == 0,
            })
            .collect::<Vec<_>>();
        if sorted.len() < cluster_slots {
            tiles.push(RecentTile::AllVersions);
        }
        tiles.push(RecentTile::NewInstance);

        let mut rows = Vec::with_capacity(2);
        for row_index in 0..2 {
            let mut row = rect()
                .horizontal()
                .width(Size::fill())
                .height(Size::flex(1.0))
                .content(Content::Flex)
                .spacing(if compact { 8. } else { 10. });
            for column in 0..columns {
                let index = row_index * columns + column;
                match tiles.get(index) {
                    Some(RecentTile::Cluster { cluster, latest }) => {
                        row = row.child(
                            RecentClusterCard {
                                cluster: cluster.clone(),
                                latest: *latest,
                                compact,
                            }
                            .into_element(),
                        );
                    }
                    Some(RecentTile::AllVersions) => {
                        row = row.child(AllVersionsTile { compact }.into_element());
                    }
                    Some(RecentTile::NewInstance) => {
                        row = row.child(
                            NewInstanceTile {
                                compact,
                                show_create: self.show_create,
                            }
                            .into_element(),
                        );
                    }
                    None => {
                        row = row.child(
                            rect()
                                .width(Size::flex(1.0))
                                .height(Size::fill())
                                .into_element(),
                        );
                    }
                }
            }
            rows.push(row.into_element());
        }

        rect()
            .vertical()
            .width(Size::flex(1.12))
            .height(Size::fill())
            .content(Content::Flex)
            .spacing(if compact { 8. } else { 10. })
            .padding(Gaps::new_symmetric(
                if compact { 12. } else { 16. },
                if compact { 12. } else { 16. },
            ))
            .corner_radius(CornerRadius::new_all(18.))
            .background(holiday::glass_fill_soft())
            .border(holiday::panel_border())
            .shadow(holiday::panel_shadow())
            .child(
                rect()
                    .horizontal()
                    .width(Size::fill())
                    .content(Content::Flex)
                    .cross_align(Alignment::Center)
                    .spacing(8.)
                    .child(
                        rect()
                            .width(Size::px(3.))
                            .height(Size::px(if compact { 11. } else { 13. }))
                            .corner_radius(CornerRadius::new_all(2.))
                            .background(RED),
                    )
                    .child(
                        label()
                            .text(t("zuchito.holiday.recents.title"))
                            .font_size(theme::text_size(if compact { 10.5 } else { 11.5 }))
                            .font_weight(FontWeight::BOLD)
                            .letter_spacing(1.0)
                            .color(FROST.with_a(0xcc)),
                    )
                    .child(rect().width(Size::flex(1.0)))
                    .child(
                        HolidayButton::ghost()
                            .height(Size::px(if compact { 22. } else { 26. }))
                            .padding(Gaps::new_symmetric(
                                if compact { 3. } else { 4. },
                                if compact { 8. } else { 10. },
                            ))
                            .corner_radius(CornerRadius::new_all(9.))
                            .font_size(theme::text_size(if compact { 9.5 } else { 10.5 }))
                            .font_weight(FontWeight::SEMI_BOLD)
                            .on_press(move |_| match stack {
                                Some(stack) => stack.set_open(true),
                                None => {
                                    let _ = RouterContext::get().push(Route::Clusters {});
                                }
                            })
                            .text(t("zuchito.holiday.recents.versions")),
                    ),
            )
            .children(rows)
    }
}

struct RecentClusterCard {
    cluster: Cluster,
    latest: bool,
    compact: bool,
}

impl PartialEq for RecentClusterCard {
    fn eq(&self, other: &Self) -> bool {
        self.cluster.id == other.cluster.id
            && self.cluster.name == other.cluster.name
            && self.cluster.mc_version == other.cluster.mc_version
            && self.cluster.mc_loader == other.cluster.mc_loader
            && self.cluster.user_created == other.cluster.user_created
            && self.cluster.cover_path == other.cluster.cover_path
            && self.cluster.linked_modpack_hash == other.cluster.linked_modpack_hash
            && self.latest == other.latest
            && self.compact == other.compact
    }
}

impl Component for RecentClusterCard {
    fn render(&self) -> impl IntoElement {
        let compact = self.compact;
        let mut active_id = use_active_cluster_id();
        let mut hovering = use_state(|| false);
        let menu = use_state(|| None::<(f32, f32)>);
        let a11y_id = use_a11y();
        let focus = use_focus(a11y_id);
        let active = *active_id.read() == Some(self.cluster.id);
        let focused = focus().is_focused();
        let hovered = *hovering.read();

        let (title, subtitle) = if self.cluster.user_created {
            (
                self.cluster.name.clone(),
                format!("{} · {}", self.cluster.mc_version, self.cluster.mc_loader),
            )
        } else {
            (
                self.cluster.mc_version.clone(),
                self.cluster.mc_loader.to_string(),
            )
        };
        let a11y_title = title.clone();
        let cluster_id = self.cluster.id;
        let on_press = move |_| {
            *active_id.write() = Some(cluster_id);
        };

        let border = if active {
            Border::new()
                .fill(RED)
                .width(1.5)
                .alignment(BorderAlignment::Inner)
        } else if focused {
            Border::new()
                .fill(GOLD)
                .width(1.5)
                .alignment(BorderAlignment::Inner)
        } else if hovered {
            Border::new()
                .fill(holiday::glass_border_bright())
                .width(1.)
                .alignment(BorderAlignment::Inner)
        } else {
            Border::new()
                .fill(holiday::glass_border())
                .width(1.)
                .alignment(BorderAlignment::Inner)
        };
        let shadow = Shadow::new()
            .blur(if active { 16. } else { 12. })
            .spread(0.)
            .x(0.)
            .y(6.)
            .color(if active {
                RED.with_a(0x2e)
            } else {
                Color::from_argb(0x40, 0x00, 0x00, 0x00)
            });

        let card = rect()
            .width(Size::fill())
            .height(Size::fill())
            .corner_radius(CornerRadius::new_all(14.))
            .overflow(Overflow::Clip)
            .background(BG_SOFT)
            .border(border)
            .shadow(shadow)
            .a11y_id(a11y_id)
            .a11y_focusable(true)
            .a11y_role(AccessibilityRole::Button)
            .a11y_alt(a11y_title)
            .on_press(on_press)
            .on_secondary_down(move |event: Event<PressEventData>| {
                if let PressEventData::Mouse(mouse) = event.data() {
                    let mut menu = menu;
                    menu.set(Some((
                        mouse.global_location.x as f32,
                        mouse.global_location.y as f32,
                    )));
                }
            })
            .on_pointer_over(move |_| hovering.set(true))
            .on_pointer_out(move |_| hovering.set(false))
            .cursor(CursorIcon::Pointer)
            .child(
                rect()
                    .position(Position::new_absolute().top(0.).left(0.))
                    .width(Size::fill())
                    .height(Size::fill())
                    .child(DynamicArt::for_cluster(&self.cluster).max_edge(ART_PREVIEW_EDGE)),
            )
            .child(
                rect()
                    .position(Position::new_absolute().top(0.).left(0.))
                    .width(Size::fill())
                    .height(Size::fill())
                    .layer(Layer::Relative(4))
                    .background(
                        LinearGradient::new()
                            .angle(0.)
                            .stop((Color::from_argb(0x00, 0x0c, 0x11, 0x10), 22.))
                            .stop((Color::from_argb(0xcc, 0x0c, 0x11, 0x10), 68.))
                            .stop((Color::from_argb(0xf2, 0x0c, 0x11, 0x10), 100.)),
                    ),
            )
            .child(
                rect()
                    .position(Position::new_absolute().top(0.).left(0.))
                    .width(Size::fill())
                    .layer(Layer::Relative(6))
                    .child(
                        rect()
                            .horizontal()
                            .padding(Gaps::new(
                                if compact { 6. } else { 8. },
                                if compact { 6. } else { 8. },
                                0.,
                                if compact { 6. } else { 8. },
                            ))
                            .spacing(5.)
                            .cross_align(Alignment::Center)
                            .maybe_child(self.latest.then(|| {
                                badge(t("zuchito.holiday.instances.latest"), RED, WHITE)
                            }))
                            .maybe_child(active.then(|| {
                                badge(t("zuchito.holiday.instances.active"), GOLD, BG_DEEP)
                            })),
                    ),
            )
            .child(
                rect()
                    .vertical()
                    .position(Position::new_absolute().bottom(0.).left(0.))
                    .width(Size::fill())
                    .padding(Gaps::new(
                        6.,
                        if compact { 8. } else { 11. },
                        if compact { 7. } else { 9. },
                        if compact { 8. } else { 11. },
                    ))
                    .spacing(0.)
                    .layer(Layer::Relative(5))
                    .child(
                        label()
                            .text(title)
                            .width(Size::fill())
                            .max_lines(1)
                            .text_overflow(TextOverflow::Ellipsis)
                            .font_size(theme::text_size(if compact { 15. } else { 18. }))
                            .font_weight(FontWeight::BOLD)
                            .color(WHITE),
                    )
                    .child(
                        label()
                            .text(subtitle)
                            .width(Size::fill())
                            .max_lines(1)
                            .text_overflow(TextOverflow::Ellipsis)
                            .font_size(theme::text_size(if compact { 10. } else { 11.5 }))
                            .font_weight(FontWeight::MEDIUM)
                            .color(FROST.with_a(0xb8)),
                    ),
            );

        rect()
            .vertical()
            .width(Size::flex(1.0))
            .height(Size::fill())
            .child(card)
            .child(
                ClusterContextMenu {
                    target: ClusterMenuTarget::for_cluster(&self.cluster, true),
                    position: menu,
                }
                .into_element(),
            )
    }
}

#[derive(PartialEq)]
struct AllVersionsTile {
    compact: bool,
}

impl Component for AllVersionsTile {
    fn render(&self) -> impl IntoElement {
        let compact = self.compact;
        let mut hovering = use_state(|| false);
        let stack = use_home_stack();
        let a11y_id = use_a11y();
        let focus = use_focus(a11y_id);
        let focused = focus().is_focused();
        let label_text = t("zuchito.holiday.instances.all_versions");
        let hot = *hovering.read() || focused;

        rect()
            .width(Size::flex(1.0))
            .height(Size::fill())
            .corner_radius(CornerRadius::new_all(14.))
            .background(if hot {
                holiday::glass_fill()
            } else {
                holiday::glass_fill_soft()
            })
            .border(
                Border::new()
                    .fill(if focused {
                        GOLD
                    } else if hot {
                        holiday::glass_border_bright()
                    } else {
                        holiday::glass_border()
                    })
                    .width(if focused { 1.5 } else { 1. })
                    .alignment(BorderAlignment::Inner),
            )
            .a11y_id(a11y_id)
            .a11y_focusable(true)
            .a11y_role(AccessibilityRole::Button)
            .a11y_alt(label_text)
            .on_press(move |_| match stack {
                Some(stack) => stack.set_open(true),
                None => {
                    let _ = RouterContext::get().push(Route::Clusters {});
                }
            })
            .on_pointer_over(move |_| hovering.set(true))
            .on_pointer_out(move |_| hovering.set(false))
            .cursor(CursorIcon::Pointer)
            .center()
            .child(
                rect()
                    .vertical()
                    .cross_align(Alignment::Center)
                    .main_align(Alignment::Center)
                    .spacing(if compact { 5. } else { 7. })
                    .child(
                        rect()
                            .width(Size::px(if compact { 34. } else { 42. }))
                            .height(Size::px(if compact { 34. } else { 42. }))
                            .corner_radius(CornerRadius::new_all(if compact { 10. } else { 12. }))
                            .background(holiday::glass_fill())
                            .border(
                                Border::new()
                                    .fill(holiday::glass_border())
                                    .width(1.)
                                    .alignment(BorderAlignment::Inner),
                            )
                            .center()
                            .child(
                                Icon::new(IconType::DotsGrid)
                                    .size(if compact { 22. } else { 28. })
                                    .color(if hot { GOLD } else { FROST }),
                            ),
                    )
                    .child(
                        label()
                            .text(label_text)
                            .font_size(theme::text_size(if compact { 10.5 } else { 12. }))
                            .font_weight(FontWeight::SEMI_BOLD)
                            .color(FROST.with_a(0xd9)),
                    ),
            )
    }
}

#[derive(PartialEq)]
struct NewInstanceTile {
    compact: bool,
    show_create: State<bool>,
}

impl Component for NewInstanceTile {
    fn render(&self) -> impl IntoElement {
        let compact = self.compact;
        let mut show_create = self.show_create;
        let mut hovering = use_state(|| false);
        let a11y_id = use_a11y();
        let focus = use_focus(a11y_id);
        let focused = focus().is_focused();
        let label_text = t("zuchito.holiday.instances.new");
        let hot = *hovering.read() || focused;

        rect()
            .width(Size::flex(1.0))
            .height(Size::fill())
            .corner_radius(CornerRadius::new_all(14.))
            .background(if hot {
                holiday::glass_fill()
            } else {
                holiday::glass_fill_soft()
            })
            .border(
                Border::new()
                    .fill(if focused {
                        GOLD
                    } else if hot {
                        holiday::glass_border_bright()
                    } else {
                        holiday::glass_border()
                    })
                    .width(if focused { 1.5 } else { 1. })
                    .alignment(BorderAlignment::Inner),
            )
            .a11y_id(a11y_id)
            .a11y_focusable(true)
            .a11y_role(AccessibilityRole::Button)
            .a11y_alt(label_text)
            .on_press(move |_| show_create.set(true))
            .on_pointer_over(move |_| hovering.set(true))
            .on_pointer_out(move |_| hovering.set(false))
            .cursor(CursorIcon::Pointer)
            .center()
            .child(
                rect()
                    .vertical()
                    .cross_align(Alignment::Center)
                    .main_align(Alignment::Center)
                    .spacing(if compact { 5. } else { 7. })
                    .child(
                        rect()
                            .width(Size::px(if compact { 34. } else { 42. }))
                            .height(Size::px(if compact { 34. } else { 42. }))
                            .corner_radius(CornerRadius::new_all(if compact { 17. } else { 21. }))
                            .background(RED.with_a(if hot { 0x30 } else { 0x1f }))
                            .border(
                                Border::new()
                                    .fill(RED.with_a(if hot { 0x99 } else { 0x59 }))
                                    .width(1.)
                                    .alignment(BorderAlignment::Inner),
                            )
                            .center()
                            .child(
                                Icon::new(IconType::Plus)
                                    .size(if compact { 18. } else { 22. })
                                    .color(RED),
                            ),
                    )
                    .child(
                        label()
                            .text(label_text)
                            .font_size(theme::text_size(if compact { 10.5 } else { 12. }))
                            .font_weight(FontWeight::SEMI_BOLD)
                            .color(FROST.with_a(0xd9)),
                    ),
            )
    }
}

#[derive(PartialEq)]
struct QuickAccessPanel {
    compact: bool,
    stack_wardrobe_buttons: bool,
}

impl Component for QuickAccessPanel {
    fn render(&self) -> impl IntoElement {
        let compact = self.compact;
        let body = if compact {
            rect()
                .vertical()
                .width(Size::fill())
                .height(Size::flex(1.0))
                .content(Content::Flex)
                .spacing(8.)
                .child(
                    rect()
                        .width(Size::fill())
                        .height(Size::flex(1.0))
                        .child(WardrobeCard {
                            compact: true,
                            stack_buttons: false,
                        }),
                )
                .child(
                    rect()
                        .width(Size::fill())
                        .height(Size::flex(1.0))
                        .child(HolidayUpdateCard { compact: true }),
                )
                .child(
                    rect()
                        .width(Size::fill())
                        .height(Size::flex(1.0))
                        .child(DiscordCard { compact: true }),
                )
                .into_element()
        } else {
            rect()
                .horizontal()
                .width(Size::fill())
                .height(Size::flex(1.0))
                .content(Content::Flex)
                .spacing(12.)
                .child(
                    rect()
                        .vertical()
                        .width(Size::flex(1.15))
                        .height(Size::fill())
                        .content(Content::Flex)
                        .spacing(12.)
                        .child(
                            rect()
                                .width(Size::fill())
                                .height(Size::flex(1.0))
                                .child(WardrobeCard {
                                    compact: false,
                                    stack_buttons: self.stack_wardrobe_buttons,
                                }),
                        )
                        .child(
                            rect()
                                .width(Size::fill())
                                .height(Size::flex(1.0))
                                .child(HolidayUpdateCard { compact: false }),
                        ),
                )
                .child(
                    rect()
                        .width(Size::flex(0.82))
                        .height(Size::fill())
                        .child(DiscordCard { compact: false }),
                )
                .into_element()
        };

        rect()
            .vertical()
            .width(Size::flex(1.0))
            .height(Size::fill())
            .content(Content::Flex)
            .spacing(if compact { 8. } else { 10. })
            .padding(Gaps::new_symmetric(
                if compact { 12. } else { 16. },
                if compact { 12. } else { 16. },
            ))
            .corner_radius(CornerRadius::new_all(18.))
            .background(holiday::glass_fill_soft())
            .border(holiday::panel_border())
            .shadow(holiday::panel_shadow())
            .child(
                rect()
                    .horizontal()
                    .width(Size::fill())
                    .content(Content::Flex)
                    .cross_align(Alignment::Center)
                    .spacing(8.)
                    .child(
                        rect()
                            .width(Size::px(3.))
                            .height(Size::px(if compact { 11. } else { 13. }))
                            .corner_radius(CornerRadius::new_all(2.))
                            .background(RED),
                    )
                    .child(
                        label()
                            .text(t("zuchito.holiday.quick.title"))
                            .font_size(theme::text_size(if compact { 10.5 } else { 11.5 }))
                            .font_weight(FontWeight::BOLD)
                            .letter_spacing(1.0)
                            .color(FROST.with_a(0xcc)),
                    ),
            )
            .child(body)
    }
}

#[derive(PartialEq)]
struct WardrobeCard {
    compact: bool,
    stack_buttons: bool,
}

impl Component for WardrobeCard {
    fn render(&self) -> impl IntoElement {
        let compact = self.compact;
        let stack_buttons = self.stack_buttons;
        let tile = if compact { 26. } else { 34. };
        let title = t("zuchito.holiday.wardrobe.title");
        let offline = t("zuchito.holiday.wardrobe.offline");
        let btn_height = if compact { 22. } else { 28. };
        let btn_font = if compact { 10. } else { 11. };

        let customize = HolidayButton::gold()
            .height(Size::px(btn_height))
            .padding(Gaps::new_symmetric(
                if compact { 3. } else { 5. },
                if compact { 7. } else { 9. },
            ))
            .spacing(4.)
            .corner_radius(CornerRadius::new_all(8.))
            .font_size(theme::text_size(btn_font))
            .font_weight(FontWeight::SEMI_BOLD)
            .on_press(|_| {
                let _ = RouterContext::get().push(Route::Wardrobe {});
            })
            .child(Icon::new(IconType::Brush01).size(if compact { 11. } else { 12. }))
            .text(t("zuchito.holiday.wardrobe.customize"));

        let equip = HolidayButton::glass()
            .height(Size::px(btn_height))
            .padding(Gaps::new_symmetric(
                if compact { 3. } else { 5. },
                if compact { 7. } else { 9. },
            ))
            .spacing(4.)
            .corner_radius(CornerRadius::new_all(8.))
            .font_size(theme::text_size(btn_font))
            .font_weight(FontWeight::SEMI_BOLD)
            .on_press(|_| {
                let _ = RouterContext::get().push(Route::Wardrobe {});
            })
            .child(Icon::new(IconType::Check).size(if compact { 11. } else { 12. }))
            .text(t("zuchito.holiday.wardrobe.equip"));

        let actions = if compact {
            rect()
                .horizontal()
                .width(Size::fill())
                .cross_align(Alignment::Center)
                .spacing(6.)
                .child(customize)
                .child(equip)
                .into_element()
        } else if stack_buttons {
            rect()
                .vertical()
                .width(Size::fill())
                .spacing(6.)
                .child(customize.width(Size::fill()))
                .child(equip.width(Size::fill()))
                .into_element()
        } else {
            rect()
                .horizontal()
                .width(Size::fill())
                .cross_align(Alignment::Center)
                .spacing(8.)
                .child(customize)
                .child(equip)
                .into_element()
        };

        rect()
            .vertical()
            .width(Size::fill())
            .height(Size::fill())
            .content(Content::Flex)
            .main_align(if compact {
                Alignment::Center
            } else {
                Alignment::Start
            })
            .padding(Gaps::new_symmetric(
                if compact { 8. } else { 11. },
                if compact { 10. } else { 12. },
            ))
            .spacing(if compact { 4. } else { 6. })
            .corner_radius(CornerRadius::new_all(14.))
            .background(holiday::glass_fill_soft())
            .border(
                Border::new()
                    .fill(holiday::glass_border())
                    .width(1.)
                    .alignment(BorderAlignment::Inner),
            )
            .child(
                rect()
                    .horizontal()
                    .width(Size::fill())
                    .content(Content::Flex)
                    .cross_align(Alignment::Center)
                    .spacing(if compact { 8. } else { 10. })
                    .child(
                        rect()
                            .width(Size::px(tile))
                            .height(Size::px(tile))
                            .corner_radius(CornerRadius::new_all(if compact { 8. } else { 10. }))
                            .background(holiday::glass_fill())
                            .border(
                                Border::new()
                                    .fill(holiday::glass_border())
                                    .width(1.)
                                    .alignment(BorderAlignment::Inner),
                            )
                            .center()
                            .child(
                                Icon::new(IconType::Brush01)
                                    .size(if compact { 14. } else { 18. })
                                    .color(GOLD),
                            ),
                    )
                    .child(
                        rect()
                            .vertical()
                            .width(Size::flex(1.0))
                            .spacing(1.)
                            .child(
                                label()
                                    .text(title)
                                    .width(Size::fill())
                                    .max_lines(1)
                                    .text_overflow(TextOverflow::Ellipsis)
                                    .font_size(theme::text_size(if compact { 11. } else { 13. }))
                                    .font_weight(FontWeight::SEMI_BOLD)
                                    .color(FROST),
                            )
                            .child(
                                rect()
                                    .horizontal()
                                    .cross_align(Alignment::Center)
                                    .spacing(5.)
                                    .child(
                                        rect()
                                            .width(Size::px(5.))
                                            .height(Size::px(5.))
                                            .corner_radius(CornerRadius::new_all(2.5))
                                            .background(MINT),
                                    )
                                    .child(
                                        label()
                                            .text(offline)
                                            .font_size(theme::text_size(if compact { 9. } else { 10. }))
                                            .font_weight(FontWeight::MEDIUM)
                                            .color(MINT.with_a(0xd9)),
                                    ),
                            ),
                    ),
            )
            .maybe(!compact, |card| {
                card.child(rect().width(Size::fill()).height(Size::flex(1.0)))
            })
            .child(actions)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum HolidayUpdateState {
    Idle,
    Checking,
    UpToDate,
    Available { version: String, url: String },
    Failed,
}

fn start_update_check(mut state: State<HolidayUpdateState>) {
    if matches!(*state.peek(), HolidayUpdateState::Checking) {
        return;
    }
    state.set(HolidayUpdateState::Checking);
    spawn_in_window(async move {
        let result = match crate::launcher::state() {
            Ok(launcher) => updater::fetch_latest_release(&launcher.services.requester).await,
            Err(err) => Err(anyhow::anyhow!(err.to_string())),
        };
        let next = match result {
            Ok(release) => match updater::display_version(&release.tag_name) {
                Some(version) if updater::is_newer_version(&version, CURRENT_VERSION) => {
                    HolidayUpdateState::Available {
                        version,
                        url: updater::release_link(&release),
                    }
                }
                Some(_) => HolidayUpdateState::UpToDate,
                None => HolidayUpdateState::Failed,
            },
            Err(err) => {
                tracing::debug!("holiday update card check failed: {err:#}");
                HolidayUpdateState::Failed
            }
        };
        state.set(next);
    });
}

#[derive(PartialEq)]
struct HolidayUpdateCard {
    compact: bool,
}

impl Component for HolidayUpdateCard {
    fn render(&self) -> impl IntoElement {
        let compact = self.compact;
        let state = use_state(|| HolidayUpdateState::Idle);
        use_side_effect(move || {
            if *state.peek() == HolidayUpdateState::Idle {
                start_update_check(state);
            }
        });

        let current = state.read().clone();
        let checking = matches!(
            &current,
            HolidayUpdateState::Idle | HolidayUpdateState::Checking
        );
        let available = match &current {
            HolidayUpdateState::Available { version, url } => {
                Some((version.clone(), url.clone()))
            }
            _ => None,
        };
        let has_update = available.is_some();
        let (title, title_color) = if has_update {
            (t("zuchito.holiday.update.available_title"), GOLD)
        } else {
            (t("zuchito.holiday.update.title"), FROST)
        };
        let (status, status_color) = match &current {
            HolidayUpdateState::Idle | HolidayUpdateState::Checking => (
                t("zuchito.settings.updates.checking").to_string(),
                FROST.with_a(0xcc),
            ),
            HolidayUpdateState::UpToDate => (
                t("zuchito.settings.updates.up_to_date").to_string(),
                MINT,
            ),
            HolidayUpdateState::Available { version, .. } => (
                tf("zuchito.settings.updates.available", &[version]),
                GOLD,
            ),
            HolidayUpdateState::Failed => (
                t("zuchito.holiday.update.unavailable").to_string(),
                Color::from_rgb(0xe9, 0x8e, 0x98),
            ),
        };

        let button_height = if compact { 22. } else { 30. };
        let button = if let Some((_version, url)) = available {
            HolidayButton::red()
                .width(Size::fill())
                .height(Size::px(button_height))
                .padding(Gaps::new_symmetric(
                    if compact { 3. } else { 5. },
                    if compact { 8. } else { 10. },
                ))
                .spacing(if compact { 4. } else { 6. })
                .corner_radius(CornerRadius::new_all(if compact { 8. } else { 9. }))
                .font_size(theme::text_size(if compact { 10. } else { 11.5 }))
                .font_weight(FontWeight::SEMI_BOLD)
                .on_press(move |_| crate::platform::open_url(&url))
                .child(Icon::new(IconType::Download01).size(if compact { 11. } else { 13. }))
                .text(t("zuchito.holiday.update.download"))
                .into_element()
        } else {
            HolidayButton::glass()
                .width(Size::fill())
                .height(Size::px(button_height))
                .enabled(!checking)
                .padding(Gaps::new_symmetric(
                    if compact { 3. } else { 5. },
                    if compact { 8. } else { 10. },
                ))
                .spacing(if compact { 4. } else { 6. })
                .corner_radius(CornerRadius::new_all(if compact { 8. } else { 9. }))
                .font_size(theme::text_size(if compact { 10. } else { 11.5 }))
                .font_weight(FontWeight::SEMI_BOLD)
                .on_press(move |_| start_update_check(state))
                .child(Icon::new(IconType::RefreshCcw02).size(if compact { 10. } else { 12. }))
                .text(t("zuchito.settings.updates.check"))
                .into_element()
        };

        let icon_tile = if compact { 26. } else { 34. };
        rect()
            .vertical()
            .width(Size::fill())
            .height(Size::fill())
            .content(Content::Flex)
            .main_align(if compact {
                Alignment::Center
            } else {
                Alignment::Start
            })
            .padding(Gaps::new_symmetric(
                if compact { 8. } else { 11. },
                if compact { 10. } else { 12. },
            ))
            .spacing(if compact { 4. } else { 6. })
            .corner_radius(CornerRadius::new_all(14.))
            .background(holiday::glass_fill_soft())
            .border(
                Border::new()
                    .fill(if has_update {
                        GOLD.with_a(0x59)
                    } else {
                        holiday::glass_border()
                    })
                    .width(1.)
                    .alignment(BorderAlignment::Inner),
            )
            .child(
                rect()
                    .horizontal()
                    .width(Size::fill())
                    .content(Content::Flex)
                    .cross_align(Alignment::Center)
                    .spacing(if compact { 8. } else { 10. })
                    .child(
                        rect()
                            .width(Size::px(icon_tile))
                            .height(Size::px(icon_tile))
                            .corner_radius(CornerRadius::new_all(if compact { 8. } else { 10. }))
                            .background(holiday::glass_fill())
                            .border(
                                Border::new()
                                    .fill(holiday::glass_border())
                                    .width(1.)
                                    .alignment(BorderAlignment::Inner),
                            )
                            .center()
                            .child(
                                Icon::new(IconType::RefreshCcw02)
                                    .size(if compact { 13. } else { 16. })
                                    .color(if has_update { GOLD } else { FROST }),
                            ),
                    )
                    .child(
                        rect()
                            .vertical()
                            .width(Size::flex(1.0))
                            .spacing(1.)
                            .child(
                                label()
                                    .text(title)
                                    .width(Size::fill())
                                    .max_lines(1)
                                    .text_overflow(TextOverflow::Ellipsis)
                                    .font_size(theme::text_size(if compact { 10.5 } else { 12. }))
                                    .font_weight(FontWeight::BOLD)
                                    .letter_spacing(0.3)
                                    .color(title_color),
                            )
                            .child(
                                label()
                                    .text(status)
                                    .width(Size::fill())
                                    .max_lines(1)
                                    .text_overflow(TextOverflow::Ellipsis)
                                    .font_size(theme::text_size(if compact { 9. } else { 10.5 }))
                                    .font_weight(FontWeight::MEDIUM)
                                    .color(status_color),
                            ),
                    ),
            )
            .maybe(!compact, |card| {
                card.child(rect().width(Size::fill()).height(Size::flex(1.0)))
            })
            .child(button)
    }
}

#[derive(PartialEq)]
struct DiscordCard {
    compact: bool,
}

impl Component for DiscordCard {
    fn render(&self) -> impl IntoElement {
        let compact = self.compact;
        let title = t("zuchito.settings.support.discord.title");
        let caption = t("zuchito.holiday.discord.caption");
        let action = t("zuchito.holiday.discord.action");
        let button_height = if compact { 22. } else { 34. };

        let join = HolidayButton::discord()
            .width(Size::fill())
            .height(Size::px(button_height))
            .padding(Gaps::new_symmetric(
                if compact { 3. } else { 6. },
                if compact { 8. } else { 12. },
            ))
            .spacing(if compact { 4. } else { 6. })
            .corner_radius(CornerRadius::new_all(if compact { 8. } else { 10. }))
            .font_size(theme::text_size(if compact { 10. } else { 12.5 }))
            .font_weight(FontWeight::SEMI_BOLD)
            .on_press(|_| crate::platform::open_url(DISCORD_URL))
            .child(Icon::new(IconType::Discord).size(if compact { 11. } else { 14. }))
            .text(action);

        let body = if compact {
            rect()
                .vertical()
                .width(Size::fill())
                .height(Size::fill())
                .content(Content::Flex)
                .main_align(Alignment::Center)
                .padding(Gaps::new_symmetric(8., 10.))
                .spacing(4.)
                .child(
                    rect()
                        .horizontal()
                        .width(Size::fill())
                        .content(Content::Flex)
                        .cross_align(Alignment::Center)
                        .spacing(8.)
                        .child(
                            rect()
                                .width(Size::px(26.))
                                .height(Size::px(26.))
                                .corner_radius(CornerRadius::new_all(8.))
                                .background(holiday::glass_fill())
                                .border(
                                    Border::new()
                                        .fill(holiday::glass_border())
                                        .width(1.)
                                        .alignment(BorderAlignment::Inner),
                                )
                                .center()
                                .child(
                                    Icon::new(IconType::Discord)
                                        .size(16.)
                                        .color(Color::from_rgb(0xdf, 0xe3, 0xff)),
                                ),
                        )
                        .child(
                            rect()
                                .vertical()
                                .width(Size::flex(1.0))
                                .spacing(1.)
                                .child(
                                    label()
                                        .text(title)
                                        .width(Size::fill())
                                        .max_lines(1)
                                        .text_overflow(TextOverflow::Ellipsis)
                                        .font_size(theme::text_size(11.))
                                        .font_weight(FontWeight::SEMI_BOLD)
                                        .color(FROST),
                                )
                                .child(
                                    label()
                                        .text(caption)
                                        .width(Size::fill())
                                        .max_lines(1)
                                        .text_overflow(TextOverflow::Ellipsis)
                                        .font_size(theme::text_size(9.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .color(FROST.with_a(0xb3)),
                                ),
                        ),
                )
                .child(join)
                .into_element()
        } else {
            rect()
                .vertical()
                .width(Size::fill())
                .height(Size::fill())
                .content(Content::Flex)
                .main_align(Alignment::Center)
                .padding(Gaps::new_all(14.))
                .spacing(8.)
                .child(
                    rect()
                        .horizontal()
                        .width(Size::fill())
                        .main_align(Alignment::Center)
                        .child(
                            rect()
                                .width(Size::px(46.))
                                .height(Size::px(46.))
                                .corner_radius(CornerRadius::new_all(12.))
                                .background(holiday::glass_fill())
                                .border(
                                    Border::new()
                                        .fill(holiday::glass_border())
                                        .width(1.)
                                        .alignment(BorderAlignment::Inner),
                                )
                                .center()
                                .child(
                                    Icon::new(IconType::Discord)
                                        .size(24.)
                                        .color(Color::from_rgb(0xdf, 0xe3, 0xff)),
                                ),
                        ),
                )
                .child(
                    label()
                        .text(title)
                        .width(Size::fill())
                        .max_lines(1)
                        .text_overflow(TextOverflow::Ellipsis)
                        .text_align(TextAlign::Center)
                        .font_size(theme::text_size(13.))
                        .font_weight(FontWeight::SEMI_BOLD)
                        .color(FROST),
                )
                .child(
                    label()
                        .text(caption)
                        .width(Size::fill())
                        .max_lines(2)
                        .line_height(1.25)
                        .text_align(TextAlign::Center)
                        .font_size(theme::text_size(10.))
                        .font_weight(FontWeight::MEDIUM)
                        .color(FROST.with_a(0xb3)),
                )
                .child(rect().width(Size::fill()).height(Size::flex(1.0)))
                .child(join)
                .into_element()
        };

        rect()
            .vertical()
            .width(Size::fill())
            .height(Size::fill())
            .corner_radius(CornerRadius::new_all(14.))
            .overflow(Overflow::Clip)
            .border(
                Border::new()
                    .fill(holiday::glass_border())
                    .width(1.)
                    .alignment(BorderAlignment::Inner),
            )
            .background(holiday::glass_fill_soft())
            .child(body)
    }
}
