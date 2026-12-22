use freya::{
    animation::*,
    prelude::*,
    router::{RouterContext, use_route},
};

use crate::theme::{rounded, text_size};
use crate::{
    Route,
    components::{
        Avatar, HomeStack, Icon, IconType, TooltipPlacement, holiday,
        holiday::HolidayButton,
        use_home_stack, use_tooltip_anchor,
    },
    hooks::{
        settled_or_loading, try_default_account, use_active_cluster_id, use_browser_type,
        use_chat_allowed, use_chat_unread, use_clusters, use_current_account, use_dispatch,
        use_notifications_snapshot,
    },
    i18n::t,
    theme,
    utils::default_cluster,
};

const NAVBAR_INTRO_MS: u64 = 460;
const LOGO_HIDE_NAVBAR_W: f32 = 1100.;
const NAVBAR_SIDE_PADDING_PX: f32 = 40.;
const NAV_LINK_SPACING_PX: f32 = 36.;
const COMPACT_LOGO_PX: f32 = 32.;

const HOLIDAY_BRAND_TEXT_W: f32 = 1120.;
const HOLIDAY_LABELS_W: f32 = 860.;
const HOLIDAY_ACCOUNT_TEXT_W: f32 = 1080.;
const HOLIDAY_DISCORD_TEXT_W: f32 = 1160.;

#[derive(PartialEq)]
pub struct Navbar;

impl Component for Navbar {
    fn render(&self) -> impl IntoElement {
        let mut navbar_width = use_state(|| 0f32);
        let intro = use_animation(|conf| {
            conf.on_creation(OnCreation::Run);
            AnimNum::new(0., 1.)
                .time(NAVBAR_INTRO_MS)
                .ease(Ease::Out)
                .function(Function::Cubic)
        });
        let eased = intro.get().value();
        let slide = (1.0 - eased) * -theme::NAVBAR_HEIGHT_PX;

        let over_art = home_page_in_view(&use_route::<Route>(), use_home_stack());
        let measured = *navbar_width.read();
        let show_logo = measured <= 0. || measured > LOGO_HIDE_NAVBAR_W;
        let holiday_active = holiday::is_active();
        let holiday_padding = if measured > 0. && measured < 1100. {
            16.
        } else {
            28.
        };

        rect()
            .width(Size::fill())
            .height(Size::px(theme::NAVBAR_HEIGHT_PX))
            .position(Position::new_absolute().top(0.).left(0.))
            .layer(Layer::OverlayLevel(2))
            .child(
                rect()
                    .width(Size::fill())
                    .height(Size::fill())
                    .horizontal()
                    .content(Content::Flex)
                    .cross_align(Alignment::Center)
                    .padding(Gaps::new_symmetric(
                        0.0,
                        if holiday_active {
                            holiday_padding
                        } else {
                            NAVBAR_SIDE_PADDING_PX
                        },
                    ))
                    .offset_y(slide)
                    .opacity(eased)
                    .on_sized(move |event: Event<SizedEventData>| {
                        let next = event.data().area.width();
                        if (*navbar_width.peek() - next).abs() > 0.5 {
                            navbar_width.set(next);
                        }
                    })
                    .maybe_child(holiday_active.then(|| {
                        HolidayNavbar { width: measured }.into_element()
                    }))
                    .maybe_child((!holiday_active).then(|| {
                        navbar_left(show_logo, over_art).into_element()
                    }))
                    .maybe_child((!holiday_active).then(|| {
                        NavbarCenter {
                            is_small: !show_logo,
                        }
                        .into_element()
                    }))
                    .maybe_child((!holiday_active).then(|| {
                        NavbarRight { over_art }.into_element()
                    })),
            )
            .child(
                rect()
                    .window_drag()
                    .width(Size::window_percent(100.))
                    .height(Size::px(theme::NAVBAR_HEIGHT_PX))
                    .position(Position::new_absolute().top(0.).left(0.).right(0.)),
            )
    }
}

/// Home's art is only behind the navbar while the home page (not the versions page
/// it scrolls into) is in view
fn home_page_in_view(route: &Route, stack: Option<HomeStack>) -> bool {
    matches!(route, Route::Home {}) && !stack.is_some_and(|stack| *stack.on_versions.read())
}

fn navbar_left(show_logo: bool, over_art: bool) -> impl IntoElement {
    rect()
        .horizontal()
        .width(if show_logo {
            Size::flex(1.0)
        } else {
            Size::auto()
        })
        .cross_align(Alignment::Center)
        .spacing(NAV_LINK_SPACING_PX / 2.)
        .maybe(!show_logo, |el| {
            el.padding(Gaps::new(0., NAV_LINK_SPACING_PX, 0., 0.))
        })
        .child(
            Icon::new(IconType::IconLogo)
                .size(COMPACT_LOGO_PX)
                .color(primary_color(over_art))
                .into_element(),
        )
        .maybe(show_logo, |rect| {
            rect.child(NavbarLogo { over_art }.into_element())
        })
}

fn primary_color(over_art: bool) -> Color {
    if over_art {
        theme::colors::on_art()
    } else {
        theme::colors::fg_primary()
    }
}

fn secondary_color(over_art: bool) -> Color {
    if over_art {
        theme::colors::on_art_secondary()
    } else if theme::colors::is_light() {
        theme::colors::fg_secondary_pressed()
    } else {
        theme::colors::fg_secondary()
    }
}

#[derive(PartialEq)]
struct NavbarLogo {
    over_art: bool,
}

impl Component for NavbarLogo {
    fn render(&self) -> impl IntoElement {
        theme::wordmark(214., 44., primary_color(self.over_art))
    }
}

#[derive(PartialEq)]
struct NavbarCenter {
    is_small: bool,
}

impl Component for NavbarCenter {
    fn render(&self) -> impl IntoElement {
        let is_small = self.is_small;
        let route = use_route::<Route>();
        let stack = use_home_stack();
        let over_art = home_page_in_view(&route, stack);
        let on_versions = route == Route::Clusters {}
            || (matches!(route, Route::Home {})
                && stack.is_some_and(|s| *s.on_versions.read()));
        let browse_target = browse_target();

        rect()
            .horizontal()
            .width(Size::flex(1.0))
            .main_align(if is_small {
                Alignment::Start
            } else {
                Alignment::Center
            })
            .cross_align(Alignment::Center)
            .spacing(if is_small { 12. } else { 4. })
            .child(NavLink {
                active: over_art,
                target: NavTarget::Home,
                nav_label: t("zuchito.components.navbar.home"),
                over_art,
            })
            .child(NavLink {
                active: on_versions,
                target: NavTarget::Versions,
                nav_label: t("zuchito.components.navbar.versions"),
                over_art,
            })
            .child(NavLink {
                active: matches!(
                    route,
                    Route::Browser {
                        pick_cluster: true,
                        ..
                    }
                ),
                target: NavTarget::Route(browse_target),
                nav_label: t("zuchito.components.navbar.browse"),
                over_art,
            })
            .child(NavLink {
                active: route == Route::Wardrobe {},
                target: NavTarget::Route(Route::Wardrobe {}),
                nav_label: t("zuchito.components.navbar.wardrobe"),
                over_art,
            })
    }
}

/// Falls back active cluster then most recently played then Versions when none exist
fn browse_target() -> Route {
    let clusters = settled_or_loading(&use_clusters()).unwrap_or_default();
    let active = *use_active_cluster_id().read();
    let package_type = use_browser_type().read().clone();

    match default_cluster(clusters, active) {
        Some(cluster) => Route::Browser {
            cluster_id: cluster.id,
            package_type: crate::view::app::browser::browsable_type(&package_type, &cluster),
            pick_cluster: true,
        },
        None => Route::Clusters {},
    }
}

#[derive(PartialEq, Clone)]
enum NavTarget {
    Route(Route),
    /// Home's page, scrolled back up to the top if it was on the versions page
    Home,
    Versions,
}

#[derive(PartialEq)]
struct NavLink {
    active: bool,
    target: NavTarget,
    nav_label: &'static str,
    over_art: bool,
}

impl Component for NavLink {
    fn render(&self) -> impl IntoElement {
        let mut hovering = use_state(|| false);
        let a11y_id = use_a11y();
        let focused = use_focus(a11y_id);

        let active = self.active;
        let target = self.target.clone();
        let stack = use_home_stack();
        let at_home = matches!(use_route::<Route>(), Route::Home {});
        let nav_label = self.nav_label;
        let over_art = self.over_art;

        let color = if active || hovering() || focused().is_focused() {
            primary_color(over_art)
        } else {
            secondary_color(over_art)
        };

        let background = if active {
            theme::colors::ghost_overlay()
        } else if hovering() || focused().is_focused() {
            theme::colors::ghost_overlay_hover()
        } else {
            Color::TRANSPARENT
        };

        rect()
            .horizontal()
            .main_align(Alignment::Center)
            .cross_align(Alignment::Center)
            .height(Size::px(36.))
            .width(Size::px(nav_label.len() as f32 * 10. + 34.))
            .corner_radius(rounded(10.))
            .background(background)
            .maybe(active, |el| {
                el.border(
                    Border::new()
                        .fill(theme::colors::component_border())
                        .width(1.)
                        .alignment(BorderAlignment::Inner),
                )
            })
            .a11y_id(a11y_id)
            .a11y_focusable(true)
            .a11y_role(AccessibilityRole::Button)
            .on_press(move |e: Event<PressEventData>| {
                e.prevent_default();
                match &target {
                    NavTarget::Route(_) if active => {}
                    NavTarget::Route(route) => {
                        let _ = RouterContext::get().push(route.clone());
                    }
                    NavTarget::Home => {
                        if let Some(stack) = stack {
                            stack.set_open(false);
                        }
                        if !at_home {
                            let _ = RouterContext::get().push(Route::Home {});
                        }
                    }
                    NavTarget::Versions => match stack {
                        Some(stack) => {
                            stack.set_open(true);
                            if !at_home {
                                let _ = RouterContext::get().push(Route::Home {});
                            }
                        }
                        None => {
                            let _ = RouterContext::get().push(Route::Clusters {});
                        }
                    },
                }
            })
            .on_pointer_over(move |_| hovering.set(true))
            .on_pointer_out(move |_| hovering.set(false))
            .cursor(CursorIcon::Pointer)
            .child(
                label()
                    .text(nav_label)
                    .font_size(text_size(16.))
                    .font_weight(if active {
                        FontWeight::MEDIUM
                    } else {
                        FontWeight::NORMAL
                    })
                    .color(color),
            )
    }
}

#[derive(PartialEq)]
struct NavbarRight {
    over_art: bool,
}

impl Component for NavbarRight {
    fn render(&self) -> impl IntoElement {
        let foreground = self.over_art.then(theme::colors::on_art);
        let current_account = use_current_account();
        let dispatch = use_dispatch();
        let unread = use_notifications_snapshot().unread_count();
        let unread_chats = use_chat_unread();
        let chat_allowed = use_chat_allowed();

        let has_account = settled_or_loading(&current_account)
            .is_none_or(|account| account.is_some_and(|account| account.is_microsoft()));

        let account_uuid = try_default_account(&current_account)
            .map(|account| account.id.to_string())
            .unwrap_or_else(|| uuid::Uuid::nil().to_string());

        let social_dispatch = dispatch.clone();
        let toggle_social = move |_| {
            if crate::view::chat::is_chat_window_open() {
                crate::view::chat::open_chat_window();
            } else {
                social_dispatch.toggle_social();
            }
        };

        let notif_dispatch = dispatch.clone();
        let open_notifications = move |_| {
            notif_dispatch.toggle_notification_center();
        };

        let open_control_center = move |_| {
            dispatch.toggle_control_center();
        };

        rect()
            .horizontal()
            .width(Size::flex(1.0))
            .main_align(Alignment::End)
            .cross_align(Alignment::Center)
            .spacing(8.)
            .maybe_child(chat_allowed.then(|| {
                super::navbar_button(foreground)
                    .tooltip(t("zuchito.components.navbar.social"))
                    .enabled(has_account)
                    .child(social_icon(unread_chats))
                    .on_press(toggle_social)
            }))
            .child(
                super::navbar_button(foreground)
                    .tooltip(t("zuchito.components.navbar.notifications"))
                    .child(notification_bell(unread))
                    .on_press(open_notifications),
            )
            .child(
                super::navbar_button(foreground)
                    .overflow(Overflow::None)
                    .tooltip(t("zuchito.components.navbar.control_center"))
                    .padding(0.0)
                    .on_press(open_control_center)
                    .child(avatar_with_gear(account_uuid)),
            )
            .child(super::window_controls_with(
                foreground,
                super::close_launcher,
            ))
    }
}

fn avatar_with_gear(uuid: String) -> impl IntoElement {
    rect()
        .width(Size::px(28.))
        .height(Size::px(28.))
        .center()
        .child(Avatar::new(uuid).width(Size::px(28.)).height(Size::px(28.)))
        .child(
            rect()
                .position(Position::new_absolute().bottom(-7.).right(-7.))
                .width(Size::px(16.))
                .height(Size::px(16.))
                .corner_radius(rounded(7.))
                .background(theme::colors::page_elevated())
                .border(
                    Border::new()
                        .fill(theme::colors::component_border())
                        .width(1.)
                        .alignment(BorderAlignment::Inner),
                )
                .layer(Layer::Relative(3))
                .center()
                .child(
                    Icon::new(IconType::Settings02)
                        .size(12.)
                        .color(theme::colors::fg_secondary()),
                ),
        )
}

fn social_icon(unread: bool) -> impl IntoElement {
    rect()
        .width(Size::px(20.))
        .height(Size::px(20.))
        .child(Icon::new(IconType::Users01).size(20.))
        .maybe_child(unread.then(|| {
            rect()
                .position(Position::new_absolute().top(-2.).right(-2.))
                .width(Size::px(8.))
                .height(Size::px(8.))
                .corner_radius(theme::rounded(4.))
                .background(theme::colors::brand())
                .layer(Layer::Relative(3))
                .into_element()
        }))
}

fn notification_bell(unread: usize) -> impl IntoElement {
    rect()
        .width(Size::px(20.))
        .height(Size::px(20.))
        .child(Icon::new(IconType::Bell01).size(20.))
        .maybe_child((unread > 0).then(|| {
            rect()
                .position(Position::new_absolute().top(-4.).right(-4.))
                .width(Size::px(16.))
                .height(Size::px(16.))
                .corner_radius(rounded(8.))
                .background(theme::colors::danger())
                .border(
                    Border::new()
                        .fill(theme::colors::page())
                        .width(1.)
                        .alignment(BorderAlignment::Outer),
                )
                .layer(Layer::Relative(3))
                .center()
                .child(
                    label()
                        .text(if unread > 9 {
                            "9+".to_string()
                        } else {
                            unread.to_string()
                        })
                        .font_size(text_size(10.))
                        .font_weight(FontWeight::BOLD)
                        .color(Color::WHITE),
                )
                .into_element()
        }))
}

// --- Holiday / Christmas navbar -------------------------------------------------

#[derive(PartialEq)]
struct HolidayNavbar {
    width: f32,
}

impl Component for HolidayNavbar {
    fn render(&self) -> impl IntoElement {
        let width = self.width;
        let show_brand_text = width <= 0. || width >= HOLIDAY_BRAND_TEXT_W;
        let show_labels = width <= 0. || width >= HOLIDAY_LABELS_W;
        let show_account_text = width <= 0. || width >= HOLIDAY_ACCOUNT_TEXT_W;
        let show_discord_text = width <= 0. || width >= HOLIDAY_DISCORD_TEXT_W;

        rect()
            .horizontal()
            .width(Size::fill())
            .height(Size::fill())
            .content(Content::Flex)
            .cross_align(Alignment::Center)
            .spacing(8.)
            .child(HolidayBrand { show_text: show_brand_text })
            .child(
                rect()
                    .width(Size::flex(1.0))
                    .height(Size::fill())
                    .horizontal()
                    .main_align(Alignment::Center)
                    .cross_align(Alignment::Center)
                    .child(HolidayNavCenter {
                        show_labels,
                    }),
            )
            .child(HolidayNavRight {
                show_account_text,
                show_discord_text,
            })
    }
}

#[derive(PartialEq)]
struct HolidayBrand {
    show_text: bool,
}

impl Component for HolidayBrand {
    fn render(&self) -> impl IntoElement {
        rect()
            .horizontal()
            .cross_align(Alignment::Center)
            .spacing(8.)
            .child(
                rect()
                    .width(Size::px(42.))
                    .height(Size::px(42.))
                    .corner_radius(CornerRadius::new_all(12.))
                    .overflow(Overflow::Clip)
                    .background(holiday::glass_fill_soft())
                    .border(
                        Border::new()
                            .fill(holiday::glass_border())
                            .width(1.)
                            .alignment(BorderAlignment::Inner),
                    )
                    .shadow(
                        Shadow::new()
                            .blur(14.)
                            .spread(0.)
                            .x(0.)
                            .y(4.)
                            .color(Color::from_argb(0x40, 0x00, 0x00, 0x00)),
                    )
                    .child(Icon::new(IconType::IconLogo).size(42.)),
            )
            .maybe(self.show_text, |row| {
                row.child(
                    rect()
                        .vertical()
                        .spacing(0.)
                        .child(
                            rect()
                                .horizontal()
                                .cross_align(Alignment::Center)
                                .spacing(4.)
                                .child(
                                    label()
                                        .text("ZUCHITO CLIENT")
                                        .font_size(theme::text_size(13.5))
                                        .font_weight(FontWeight::BOLD)
                                        .letter_spacing(0.6)
                                        .color(holiday::FROST),
                                ),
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
                                        .background(holiday::MINT),
                                )
                                .child(
                                    label()
                                        .text(t("zuchito.holiday.navbar.edition"))
                                        .font_size(theme::text_size(8.5))
                                        .font_weight(FontWeight::MEDIUM)
                                        .letter_spacing(0.9)
                                        .color(holiday::FROST.with_a(0xa6)),
                                ),
                        ),
                )
            })
    }
}

#[derive(PartialEq)]
struct HolidayNavCenter {
    show_labels: bool,
}

impl Component for HolidayNavCenter {
    fn render(&self) -> impl IntoElement {
        let show_labels = self.show_labels;
        let route = use_route::<Route>();
        let stack = use_home_stack();
        let at_home = matches!(route, Route::Home {});
        let on_versions = route == Route::Clusters {}
            || (at_home && stack.is_some_and(|stack| *stack.on_versions.read()));
        let on_home = at_home && !on_versions;
        let on_browse = matches!(
            route,
            Route::Browser {
                pick_cluster: true,
                ..
            }
        );
        let on_wardrobe = route == Route::Wardrobe {};
        let on_settings = is_settings_route(&route);
        let browse_target = browse_target();

        rect()
            .horizontal()
            .height(Size::px(44.))
            .padding(Gaps::new_all(4.))
            .corner_radius(CornerRadius::new_all(16.))
            .background(holiday::glass_fill_soft())
            .border(holiday::panel_border())
            .shadow(
                Shadow::new()
                    .blur(16.)
                    .spread(0.)
                    .x(0.)
                    .y(6.)
                    .color(Color::from_argb(0x33, 0x00, 0x00, 0x00)),
            )
            .cross_align(Alignment::Center)
            .spacing(2.)
            .child(
                HolidayNavLink {
                    active: on_home,
                    label: t("zuchito.components.navbar.home"),
                    icon: HolidayNavIcon::House,
                    action: HolidayNavAction::Home,
                    show_label: show_labels,
                }
                .into_element(),
            )
            .child(
                HolidayNavLink {
                    active: on_versions,
                    label: t("zuchito.components.navbar.versions"),
                    icon: HolidayNavIcon::Svg(IconType::LayersThree01),
                    action: HolidayNavAction::Versions,
                    show_label: show_labels,
                }
                .into_element(),
            )
            .child(
                HolidayNavLink {
                    active: on_browse,
                    label: t("zuchito.holiday.navbar.browse_mods"),
                    icon: HolidayNavIcon::Svg(IconType::Cube01),
                    action: HolidayNavAction::Browse(browse_target),
                    show_label: show_labels,
                }
                .into_element(),
            )
            .child(
                HolidayNavLink {
                    active: on_wardrobe,
                    label: t("zuchito.components.navbar.wardrobe"),
                    icon: HolidayNavIcon::Svg(IconType::Brush01),
                    action: HolidayNavAction::Wardrobe,
                    show_label: show_labels,
                }
                .into_element(),
            )
            .child(
                HolidayNavLink {
                    active: on_settings,
                    label: t("zuchito.holiday.navbar.settings"),
                    icon: HolidayNavIcon::Svg(IconType::Settings04),
                    action: HolidayNavAction::Settings,
                    show_label: show_labels,
                }
                .into_element(),
            )
    }
}

fn is_settings_route(route: &Route) -> bool {
    matches!(
        route,
        Route::SettingsAppearance {}
            | Route::SettingsThemeEditor { .. }
            | Route::SettingsMinecraft {}
            | Route::SettingsAccounts {}
            | Route::SettingsLauncher {}
            | Route::SettingsJava {}
            | Route::SettingsStorage {}
            | Route::SettingsApis {}
            | Route::SettingsLanguage {}
            | Route::SettingsSupport {}
            | Route::SettingsDeveloper {}
            | Route::SettingsChangelog {}
            | Route::SettingsUpdates {}
    )
}

#[derive(Clone, Copy, PartialEq)]
enum HolidayNavIcon {
    House,
    Svg(IconType),
}

#[derive(Clone, PartialEq)]
enum HolidayNavAction {
    Home,
    Versions,
    Browse(Route),
    Wardrobe,
    Settings,
}

#[derive(PartialEq)]
struct HolidayNavLink {
    active: bool,
    label: &'static str,
    icon: HolidayNavIcon,
    action: HolidayNavAction,
    show_label: bool,
}

impl Component for HolidayNavLink {
    fn render(&self) -> impl IntoElement {
        let mut hovering = use_state(|| false);
        let a11y_id = use_a11y();
        let focus = use_focus(a11y_id);
        let stack = use_home_stack();
        let at_home = matches!(use_route::<Route>(), Route::Home {});

        let active = self.active;
        let show_label = self.show_label;
        let label_text = self.label;
        let icon = self.icon;
        let action = self.action.clone();
        let focused = focus().is_focused();
        let hovered = *hovering.read();
        let hot = active || hovered || focused;
        let color = if active {
            holiday::WHITE
        } else if hot {
            holiday::FROST
        } else {
            holiday::FROST.with_a(0xc4)
        };
        let tooltip = use_tooltip_anchor(
            (!show_label).then(|| Box::<str>::from(label_text)),
            TooltipPlacement::Bottom,
        );

        let mut element = rect()
            .horizontal()
            .height(Size::px(36.))
            .width(if show_label {
                Size::auto()
            } else {
                Size::px(36.)
            })
            .padding(if show_label {
                Gaps::new_symmetric(0., if active { 11. } else { 9. })
            } else {
                Gaps::new_all(0.)
            })
            .corner_radius(CornerRadius::new_all(12.))
            .cross_align(Alignment::Center)
            .main_align(Alignment::Center)
            .spacing(if show_label { 5. } else { 0. })
            .a11y_id(a11y_id)
            .a11y_focusable(true)
            .a11y_role(AccessibilityRole::Button)
            .a11y_alt(label_text)
            .on_press(move |event: Event<PressEventData>| {
                event.prevent_default();
                match &action {
                    HolidayNavAction::Home => {
                        if let Some(stack) = stack {
                            stack.set_open(false);
                        }
                        if !at_home {
                            let _ = RouterContext::get().push(Route::Home {});
                        }
                    }
                    HolidayNavAction::Versions => match stack {
                        Some(stack) => {
                            stack.set_open(true);
                            if !at_home {
                                let _ = RouterContext::get().push(Route::Home {});
                            }
                        }
                        None => {
                            let _ = RouterContext::get().push(Route::Clusters {});
                        }
                    },
                    HolidayNavAction::Browse(route) => {
                        if !active {
                            let _ = RouterContext::get().push(route.clone());
                        }
                    }
                    HolidayNavAction::Wardrobe => {
                        if !active {
                            let _ = RouterContext::get().push(Route::Wardrobe {});
                        }
                    }
                    HolidayNavAction::Settings => {
                        if !active {
                            let _ = RouterContext::get().push(Route::SettingsAppearance {});
                        }
                    }
                }
            })
            .on_pointer_over(move |_| hovering.set(true))
            .on_pointer_out(move |_| hovering.set(false))
            .cursor(CursorIcon::Pointer);

        element = if active {
            element
                .background(Color::from_argb(0x2b, 0xe0, 0x3e, 0x4b))
                .border(
                    Border::new()
                        .fill(if focused {
                            holiday::GOLD
                        } else {
                            Color::from_argb(0x52, 0xe0, 0x3e, 0x4b)
                        })
                        .width(1.)
                        .alignment(BorderAlignment::Inner),
                )
        } else if focused {
            element
                .background(holiday::glass_fill())
                .border(
                    Border::new()
                        .fill(holiday::GOLD)
                        .width(1.5)
                        .alignment(BorderAlignment::Inner),
                )
        } else if hovered {
            element
                .background(holiday::glass_fill_soft())
                .border(
                    Border::new()
                        .fill(holiday::glass_border())
                        .width(1.)
                        .alignment(BorderAlignment::Inner),
                )
        } else {
            element.border(
                Border::new()
                    .fill(Color::TRANSPARENT)
                    .width(1.)
                    .alignment(BorderAlignment::Inner),
            )
        };

        let icon_size = if show_label { 14. } else { 17. };
        element = element.child(match icon {
            HolidayNavIcon::House => house_icon(icon_size, color),
            HolidayNavIcon::Svg(kind) => Icon::new(kind)
                .size(icon_size)
                .color(color)
                .into_element(),
        });
        if show_label {
            element = element.child(
                label()
                    .text(label_text)
                    .max_lines(1)
                    .font_size(theme::text_size(11.5))
                    .font_weight(if active {
                        FontWeight::SEMI_BOLD
                    } else {
                        FontWeight::MEDIUM
                    })
                    .letter_spacing(0.2)
                    .color(color),
            );
        }

        tooltip.attach(element)
    }
}

fn house_icon(size: f32, color: Color) -> Element {
    rect()
        .width(Size::px(size))
        .height(Size::px(size))
        .child(
            rect()
                .position(
                    Position::new_absolute()
                        .top(size * 0.08)
                        .left(size * 0.24),
                )
                .width(Size::px(size * 0.52))
                .height(Size::px(size * 0.52))
                .corner_radius(CornerRadius::new_all(1.5))
                .background(color)
                .rotate(45.),
        )
        .child(
            rect()
                .position(
                    Position::new_absolute()
                        .top(size * 0.02)
                        .right(size * 0.14),
                )
                .width(Size::px(size * 0.11))
                .height(Size::px(size * 0.22))
                .corner_radius(CornerRadius::new_all(1.))
                .background(color),
        )
        .child(
            rect()
                .position(
                    Position::new_absolute()
                        .bottom(size * 0.10)
                        .left(size * 0.20),
                )
                .width(Size::px(size * 0.60))
                .height(Size::px(size * 0.46))
                .corner_radius(CornerRadius::new_all(1.8))
                .background(color),
        )
        .into_element()
}

#[derive(PartialEq)]
struct HolidayNavRight {
    show_account_text: bool,
    show_discord_text: bool,
}

impl Component for HolidayNavRight {
    fn render(&self) -> impl IntoElement {
        let show_account_text = self.show_account_text;
        let show_discord_text = self.show_discord_text;

        let current_account = use_current_account();
        let dispatch = use_dispatch();
        let unread = use_notifications_snapshot().unread_count();
        let account_uuid = try_default_account(&current_account)
            .map(|account| account.id.to_string())
            .unwrap_or_else(|| uuid::Uuid::nil().to_string());
        let (account_name, account_status, status_color) = match settled_or_loading(&current_account)
        {
            None => (
                t("zuchito.components.control_center.loading").to_string(),
                t("zuchito.components.control_center.loading").to_string(),
                holiday::FROST.with_a(0xa6),
            ),
            Some(None) => (
                t("zuchito.components.control_center.not_signed_in").to_string(),
                t("zuchito.components.control_center.sign_in").to_string(),
                holiday::GOLD,
            ),
            Some(Some(account)) => {
                let microsoft = account.is_microsoft();
                (
                    account.username.clone(),
                    if microsoft {
                        t("zuchito.components.control_center.microsoft_account").to_string()
                    } else {
                        t("zuchito.components.control_center.offline_account").to_string()
                    },
                    if microsoft {
                        holiday::MINT
                    } else {
                        holiday::GOLD
                    },
                )
            }
        };

        let account_dispatch = dispatch.clone();
        let mut account_button = HolidayButton::glass()
            .height(Size::px(36.))
            .padding(Gaps::new_symmetric(
                4.,
                if show_account_text { 9. } else { 4. },
            ))
            .spacing(7.)
            .corner_radius(CornerRadius::new_all(14.))
            .tooltip(t("zuchito.components.navbar.control_center"))
            .on_press(move |_| account_dispatch.toggle_control_center())
            .child(
                Avatar::new(account_uuid)
                    .width(Size::px(28.))
                    .height(Size::px(28.)),
            );
        if show_account_text {
            account_button = account_button.child(
                rect()
                    .vertical()
                    .width(Size::px(92.))
                    .spacing(0.)
                    .child(
                        label()
                            .text(account_name)
                            .width(Size::fill())
                            .max_lines(1)
                            .text_overflow(TextOverflow::Ellipsis)
                            .font_size(theme::text_size(11.5))
                            .font_weight(FontWeight::SEMI_BOLD)
                            .color(holiday::FROST),
                    )
                    .child(
                        rect()
                            .horizontal()
                            .width(Size::fill())
                            .cross_align(Alignment::Center)
                            .spacing(4.)
                            .child(
                                rect()
                                    .width(Size::px(5.))
                                    .height(Size::px(5.))
                                    .corner_radius(CornerRadius::new_all(2.5))
                                    .background(status_color),
                            )
                            .child(
                                label()
                                    .text(account_status)
                                    .width(Size::fill())
                                    .max_lines(1)
                                    .text_overflow(TextOverflow::Ellipsis)
                                    .font_size(theme::text_size(9.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .color(status_color),
                            ),
                    ),
            );
        }

        let notif_dispatch = dispatch.clone();
        let bell = HolidayButton::glass()
            .icon()
            .tooltip(t("zuchito.components.navbar.notifications"))
            .on_press(move |_| notif_dispatch.toggle_notification_center())
            .child(
                rect()
                    .width(Size::px(20.))
                    .height(Size::px(20.))
                    .child(Icon::new(IconType::Bell01).size(20.))
                    .maybe_child((unread > 0).then(|| {
                        rect()
                            .position(Position::new_absolute().top(-5.).right(-5.))
                            .width(Size::px(16.))
                            .height(Size::px(16.))
                            .corner_radius(CornerRadius::new_all(8.))
                            .background(holiday::RED)
                            .border(
                                Border::new()
                                    .fill(holiday::BG_DEEP)
                                    .width(1.5)
                                    .alignment(BorderAlignment::Outer),
                            )
                            .layer(Layer::Relative(3))
                            .center()
                            .child(
                                label()
                                    .text(if unread > 9 {
                                        "9+".to_string()
                                    } else {
                                        unread.to_string()
                                    })
                                    .font_size(theme::text_size(8.5))
                                    .font_weight(FontWeight::BOLD)
                                    .color(holiday::WHITE),
                            )
                            .into_element()
                    })),
            );

        let discord_label = t("zuchito.holiday.navbar.discord");
        let discord = if show_discord_text {
            HolidayButton::glass()
                .height(Size::px(36.))
                .padding(Gaps::new_symmetric(6., 12.))
                .spacing(6.)
                .corner_radius(CornerRadius::new_all(14.))
                .font_size(theme::text_size(11.5))
                .font_weight(FontWeight::SEMI_BOLD)
                .tooltip(discord_label)
                .on_press(|_| {
                    crate::platform::open_url(zuchito_common::constants::DISCORD_URL);
                })
                .child(Icon::new(IconType::Discord).size(15.))
                .text(discord_label)
        } else {
            HolidayButton::glass()
                .icon()
                .tooltip(discord_label)
                .on_press(|_| {
                    crate::platform::open_url(zuchito_common::constants::DISCORD_URL);
                })
                .child(Icon::new(IconType::Discord).size(16.))
        };

        rect()
            .horizontal()
            .cross_align(Alignment::Center)
            .main_align(Alignment::End)
            .spacing(6.)
            .child(account_button)
            .child(bell)
            .child(discord)
            .child(super::window_controls_with(
                Some(holiday::FROST),
                super::close_launcher,
            ))
    }
}
