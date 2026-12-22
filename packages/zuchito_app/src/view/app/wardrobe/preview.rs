use std::path::PathBuf;

use freya::prelude::*;
use zuchito_polyplus::api::{self, SkinModel};
use zuchito_polyplus::colors::{AURA_SLOT, SavedColors};
use uuid::Uuid;

use super::page::{
    BACK_VIEW_TYPES, Selection, Shared, WardrobeData, collection_label, perform, perform_then,
    pet_thumbnail, pick_key, store_claim_group, toggle_owned, variant_options,
};
use super::parts::{BACK_YAW, CapeSource, FRONT_YAW, LookThumb, money};
use crate::components::{
    Button, ColorPicker, ColorSlot, Icon, IconType, ScrollArea, Segment, SegmentedControl,
    TextInput, dropped_skin,
};
use crate::hooks::wardrobe::{
    ColorEdit, CosmeticBundleKeys, WardrobeAction, use_cosmetic_bundle, use_transactions,
};
use crate::hooks::{query_error, query_is_loading, settled_or_loading};
use crate::i18n::{t, tf};
use crate::theme::{colors, rounded, text_size};
use crate::ui::border_all_color;

fn panel_box() -> Rect {
    rect()
        .corner_radius(rounded(12.))
        .background(colors::page_elevated())
        .border(border_all_color(1., colors::component_border()))
        .overflow(Overflow::Clip)
}

fn wardrobe_panel() -> Rect {
    rect()
        .corner_radius(rounded(16.))
        .background(colors::page_elevated())
        .border(border_all_color(1., colors::component_border()))
}

fn centered_block(text: &str) -> Element {
    rect()
        .width(Size::fill())
        .height(Size::px(360.))
        .main_align(Alignment::Center)
        .child(
            label()
                .text(text.to_string())
                .width(Size::fill())
                .text_align(TextAlign::Center)
                .font_size(text_size(12.))
                .color(colors::fg_secondary()),
        )
        .into_element()
}

fn status_text(status: &Option<String>) -> Option<Element> {
    status.as_ref().map(|text| {
        label()
            .text(text.clone())
            .width(Size::fill())
            .font_size(text_size(12.))
            .color(colors::fg_secondary())
            .into_element()
    })
}

fn chip_rows(chips: Vec<Element>) -> Element {
    let mut rows = rect().vertical().width(Size::fill()).spacing(6.);
    for chunk in chips.chunks(3) {
        rows = rows.child(
            rect()
                .horizontal()
                .width(Size::fill())
                .spacing(6.)
                .children(chunk.iter().cloned()),
        );
    }
    rows.into_element()
}

#[derive(PartialEq)]
pub(super) struct RightColumn {
    pub data: WardrobeData,
    pub shared: Shared,
}

impl Component for RightColumn {
    fn render(&self) -> impl IntoElement {
        let shared = self.shared;
        let mut adding_skin = shared.adding_skin;
        let data = &self.data;
        let store_enabled = data.plus_available();

        let panel = if *adding_skin.read() && store_enabled {
            AddSkinPanel {
                account: data.account,
                offline: data.offline,
                busy: data.busy,
                shared,
                on_close: EventHandler::new(move |()| {
                    if let Some(mut open) = adding_skin.try_write() {
                        *open = false;
                    }
                }),
            }
            .into_element()
        } else {
            PreviewPanel {
                data: data.clone(),
                shared,
            }
            .into_element()
        };

        rect()
            .vertical()
            .width(Size::fill())
            .height(Size::fill())
            .content(Content::Flex)
            .spacing(12.)
            .maybe_child(
                (store_enabled && data.outfits_error.is_none()).then(|| OutfitSwitcher {
                    data: data.clone(),
                    shared,
                }),
            )
            .child(
                rect()
                    .width(Size::fill())
                    .height(Size::flex(1.0))
                    .child(panel),
            )
    }
}

#[derive(PartialEq)]
struct OutfitSwitcher {
    data: WardrobeData,
    shared: Shared,
}

impl Component for OutfitSwitcher {
    fn render(&self) -> impl IntoElement {
        let data = &self.data;
        let shared = self.shared;
        let outfits = data.outfits_in_order();
        let active_id = data.outfits.as_ref().and_then(|list| list.active_outfit_id);
        let active = outfits.iter().find(|outfit| Some(outfit.id) == active_id);
        let loaded = data.outfits.is_some();
        let can_cycle =
            !data.busy && loaded && !outfits.is_empty() && (active.is_none() || outfits.len() > 1);
        let text = match active {
            Some(outfit) => outfit.name.clone(),
            None if !loaded => t("zuchito.wardrobe.preview.outfits_loading").into(),
            None if outfits.is_empty() => t("zuchito.wardrobe.preview.no_outfits").into(),
            None => t("zuchito.wardrobe.preview.no_outfit_selected").into(),
        };
        let account = data.account;

        let step = |direction: isize| {
            let index = outfits
                .iter()
                .position(|outfit| Some(outfit.id) == active_id);
            let next = match index {
                None if direction > 0 => outfits.first(),
                None => outfits.last(),
                Some(index) => {
                    let len = outfits.len() as isize;
                    outfits.get((index as isize + direction).rem_euclid(len) as usize)
                }
            };
            match next {
                Some(outfit) => shared.run(WardrobeAction::ApplyOutfit {
                    account,
                    id: outfit.id,
                    name: outfit.name.clone(),
                }),
                None => EventHandler::new(|()| {}),
            }
        };

        let previous = step(-1);
        let next = step(1);
        let create = shared.run(WardrobeAction::CreateOutfit { account });

        rect()
            .horizontal()
            .width(Size::fill())
            .height(Size::px(32.))
            .content(Content::Flex)
            .cross_align(Alignment::Center)
            .spacing(8.)
            .child(
                Button::new()
                    .secondary()
                    .icon()
                    .tooltip(t("zuchito.wardrobe.preview.previous_outfit"))
                    .enabled(can_cycle)
                    .on_press(move |_| previous.call(()))
                    .child(Icon::new(IconType::ArrowLeft).size(14.)),
            )
            .child(
                rect()
                    .width(Size::flex(1.0))
                    .height(Size::fill())
                    .center()
                    .padding(Gaps::new_symmetric(0., 10.))
                    .corner_radius(rounded(8.))
                    .background(colors::component_bg())
                    .border(border_all_color(1., colors::component_border()))
                    .child(
                        label()
                            .text(text)
                            .max_lines(1)
                            .text_overflow(TextOverflow::Ellipsis)
                            .font_size(text_size(12.))
                            .font_weight(FontWeight::MEDIUM)
                            .color(if active.is_some() {
                                colors::fg_primary()
                            } else {
                                colors::fg_secondary()
                            }),
                    ),
            )
            .child(
                Button::new()
                    .secondary()
                    .icon()
                    .tooltip(t("zuchito.wardrobe.preview.next_outfit"))
                    .enabled(can_cycle)
                    .on_press(move |_| next.call(()))
                    .child(Icon::new(IconType::ArrowRight).size(14.)),
            )
            .child(
                Button::new()
                    .secondary()
                    .icon()
                    .tooltip(t("zuchito.wardrobe.preview.new_outfit"))
                    .enabled(!data.busy && loaded)
                    .on_press(move |_| create.call(()))
                    .child(Icon::new(IconType::Plus).size(14.)),
            )
    }
}

#[derive(PartialEq)]
struct PreviewPanel {
    data: WardrobeData,
    shared: Shared,
}

impl Component for PreviewPanel {
    fn render(&self) -> impl IntoElement {
        let data = &self.data;
        let shared = self.shared;
        let picked = shared.selection.read().clone();
        let status = shared.status.read().clone();

        let owned = match &picked {
            Some(Selection::Owned(id)) => data.group(*id),
            _ => None,
        };
        let heading: Option<(String, String)> = match &picked {
            Some(Selection::MojangCape(id)) => data.mojang_cape(id).map(|cape| {
                (
                    cape.alias.clone(),
                    t("zuchito.wardrobe.minecraft_cape").to_string(),
                )
            }),
            Some(Selection::Shop(id)) => data.store_item(*id).map(|item| {
                (
                    item.name.clone(),
                    item.description
                        .clone()
                        .filter(|text| !text.trim().is_empty())
                        .unwrap_or_else(|| t("zuchito.wardrobe.price.free").to_string()),
                )
            }),
            Some(Selection::Outfit(id)) => data.outfit(*id).map(|outfit| {
                (
                    outfit.name.clone(),
                    t("zuchito.wardrobe.preview.outfit").to_string(),
                )
            }),
            Some(Selection::Skin(id)) => data.skin(*id).map(|skin| {
                (
                    skin.name.clone(),
                    if skin.model == SkinModel::Slim {
                        t("zuchito.wardrobe.preview.slim_skin").to_string()
                    } else {
                        t("zuchito.wardrobe.preview.classic_skin").to_string()
                    },
                )
            }),
            Some(Selection::Owned(_)) => {
                owned.map(|group| (group.name.clone(), collection_label(group.kind)))
            }
            Some(Selection::Emote(id)) => {
                data.emotes()
                    .iter()
                    .find(|emote| emote.id == *id)
                    .map(|emote| {
                        (
                            emote.name.clone(),
                            collection_label(api::CosmeticType::Emote),
                        )
                    })
            }
            _ => None,
        };

        let show_back = faces_back(picked.as_ref(), owned.map(|group| group.kind));

        let variants = owned
            .map(|group| (group, variant_options(group)))
            .filter(|(_, options)| options.len() > 1)
            .map(|(group, options)| {
                let current = pick_key(group, &data.pick(group));
                let chips: Vec<Element> = options
                    .into_iter()
                    .map(|(text, pick)| {
                        let group_key = group.key();
                        let mut picks = shared.variant_picks;
                        let mut trying_on = shared.trying_on;
                        VariantChip {
                            selected: !pick.is_empty() && pick_key(group, &pick) == current,
                            text,
                            // Picking only previews; the Equip button below applies it
                            on_press: EventHandler::new(move |()| {
                                picks.write().insert(group_key, pick.clone());
                                trying_on.set(true);
                            }),
                        }
                        .into_element()
                    })
                    .collect();
                let equip = toggle_owned(data, group);
                let worn = data.pick_worn(group);
                let mut status = shared.status;
                let mut trying_on = shared.trying_on;
                rect()
                    .vertical()
                    .width(Size::fill())
                    .padding(Gaps::new_all(10.))
                    .spacing(8.)
                    .corner_radius(rounded(12.))
                    .background(colors::component_bg())
                    .border(border_all_color(1., colors::component_border()))
                    .child(
                        label()
                            .text(t("zuchito.wardrobe.preview.variants"))
                            .font_size(text_size(12.))
                            .color(colors::fg_secondary()),
                    )
                    .child(chip_rows(chips))
                    .child(
                        Button::new()
                            .primary()
                            .width(Size::fill())
                            .enabled(!data.busy)
                            .on_press(move |_| match &equip {
                                Ok(keys) => {
                                    trying_on.set(false);
                                    perform(shared.action, shared.status, keys.clone());
                                }
                                Err(message) => status.set(Some(message.clone())),
                            })
                            .child(
                                Icon::new(if worn {
                                    IconType::XClose
                                } else {
                                    IconType::Plus
                                })
                                .size(14.),
                            )
                            .text(if worn {
                                t("zuchito.wardrobe.action.unequip")
                            } else {
                                t("zuchito.wardrobe.action.equip")
                            }),
                    )
                    .into_element()
            });

        let particles = owned
            .filter(|group| group.kind == api::CosmeticType::Aura)
            .map(|_| {
                let current = data.particle_color();
                let account = data.account;
                let set = move |color: Option<i32>| {
                    if color != current {
                        perform(
                            shared.action,
                            shared.status,
                            WardrobeAction::ParticleColor { account, color },
                        );
                    }
                };
                let alpha = current.map_or(0xFF, |color| (color as u32) >> 24);
                let shown = current.map_or(Color::WHITE, |color| {
                    Color::from_rgb((color >> 16) as u8, (color >> 8) as u8, color as u8)
                });
                rect()
                    .horizontal()
                    .width(Size::fill())
                    .content(Content::Flex)
                    .padding(Gaps::new_all(10.))
                    .spacing(8.)
                    .cross_align(Alignment::Center)
                    .corner_radius(rounded(12.))
                    .background(colors::component_bg())
                    .border(border_all_color(1., colors::component_border()))
                    .child(
                        label()
                            .text(t("zuchito.wardrobe.preview.particle_color"))
                            .width(Size::flex(1.))
                            .font_size(text_size(12.))
                            .color(colors::fg_secondary()),
                    )
                    .maybe_child(current.is_some().then(|| {
                        Button::new()
                            .ghost()
                            .small()
                            .enabled(!data.busy)
                            .on_press(move |_| set(None))
                            .text(t("zuchito.common.reset"))
                    }))
                    .child(
                        ColorPicker::new(shown, |_| {}).on_close(move |picked: Color| {
                            let rgb = (u32::from(picked.r()) << 16)
                                | (u32::from(picked.g()) << 8)
                                | u32::from(picked.b());
                            set(Some((alpha << 24 | rgb) as i32));
                        }),
                    )
                    .into_element()
            });
        let colors = owned.map(|group| {
            let cosmetics = data
                .resolved_pick(group)
                .into_iter()
                .filter_map(|(_, id)| Some((id, CosmeticBundleKeys::of(data.variant(id)?.1)?)))
                .collect();
            ColorEditor {
                account: data.account,
                name: group.name.clone(),
                aura: group.kind == api::CosmeticType::Aura,
                cosmetics,
                saved: data.colors.clone(),
                error: data.colors_error.clone(),
                busy: data.busy,
                shared,
            }
            .into_element()
        });
        let claim = match &picked {
            Some(Selection::Shop(id)) => data.store_item(*id).map(|item| {
                let owned = data.fully_owned(item);
                let group = store_claim_group(item);
                let account = data.account;
                let action = shared.action;
                let status = shared.status;
                rect()
                    .vertical()
                    .width(Size::fill())
                    .padding(Gaps::new_all(10.))
                    .spacing(8.)
                    .corner_radius(rounded(12.))
                    .background(colors::component_bg())
                    .border(border_all_color(1., colors::component_border()))
                    .child(
                        Button::new()
                            .primary()
                            .width(Size::fill())
                            .enabled(!data.busy && !owned)
                            .on_press(move |_| {
                                perform(
                                    action,
                                    status,
                                    WardrobeAction::Claim {
                                        account,
                                        group: group.clone(),
                                    },
                                );
                            })
                            .child(Icon::new(if owned {
                                IconType::Check
                            } else {
                                IconType::Plus
                            }).size(14.))
                            .text(if owned {
                                t("zuchito.wardrobe.action.owned")
                            } else {
                                t("zuchito.wardrobe.action.claim")
                            }),
                    )
                    .into_element()
            }),
            _ => None,
        };
        let footer: Vec<Element> = claim
            .into_iter()
            .chain(variants)
            .chain(particles)
            .chain(colors)
            .collect();

        let mut overlay = rect()
            .position(Position::new_absolute().top(0.).left(0.))
            .layer(Layer::Relative(1))
            .vertical()
            .width(Size::fill())
            .padding(Gaps::new_all(18.))
            .spacing(8.)
            .interactive(false);
        if let Some((title, subtitle)) = heading {
            overlay = overlay.child(
                rect()
                    .vertical()
                    .child(
                        label()
                            .text(title)
                            .max_lines(1)
                            .font_size(text_size(14.))
                            .font_weight(FontWeight::MEDIUM)
                            .color(colors::fg_primary()),
                    )
                    .child(
                        label()
                            .text(subtitle)
                            .max_lines(1)
                            .font_size(text_size(12.))
                            .color(colors::fg_secondary()),
                    ),
            );
        }
        overlay = overlay.maybe_child(status_text(&status));

        let trying_on = *shared.trying_on.read();
        let (skin, cape) = match &picked {
            Some(Selection::Skin(id)) => (
                data.skin(*id)
                    .map(|skin| (skin.url.clone(), skin.model == SkinModel::Slim)),
                data.current_cape(),
            ),
            Some(Selection::Outfit(id)) => match data.outfit(*id) {
                Some(outfit) => data.outfit_look(outfit),
                None => (None, data.current_cape()),
            },
            Some(Selection::MojangCape(id)) if trying_on => (
                None,
                data.mojang_cape(id)
                    .map(|cape| CapeSource::Mojang(cape.url.clone())),
            ),
            Some(Selection::Owned(_))
                if trying_on
                    && owned.is_some_and(|group| group.kind == api::CosmeticType::Cape) =>
            {
                (
                    None,
                    owned
                        .and_then(|group| data.selected_variant(group))
                        .and_then(|variant| data.bundle_keys(variant))
                        .map(CapeSource::Plus),
                )
            }
            _ => (None, data.current_cape()),
        };

        let outfit = match &picked {
            Some(Selection::Outfit(id)) => data.outfit(*id),
            _ => None,
        };
        let equipped = outfit.map_or_else(|| data.equipped(), |outfit| outfit.equipped.clone());
        let particle_color =
            outfit.map_or_else(|| data.particle_color(), |outfit| outfit.particle_color);
        let tried = owned.filter(|_| trying_on);
        let mut equipped = equipped;
        let try_on: Vec<_> = tried.map_or_else(Vec::new, |group| {
            // Hide the group's other slots so switching hands doesn't show both
            equipped.retain(|_, id| group.variants.iter().all(|variant| variant.id != *id));
            data.pick_bundles(group)
        });
        let cosmetics = data.look_cosmetics(&equipped, try_on);
        let emote = match &picked {
            Some(Selection::Emote(id)) => data
                .emotes()
                .iter()
                .find(|emote| emote.id == *id)
                .and_then(|emote| emote.url.clone()),
            _ => None,
        };

        panel_box()
            .width(Size::fill())
            .height(Size::fill())
            .vertical()
            .content(Content::Flex)
            .main_align(Alignment::Center)
            .cross_align(Alignment::Center)
            .child(
                rect()
                    .width(Size::fill())
                    // Beside a footer the model shrinks, clear of it and of the heading
                    .padding(Gaps::new(
                        if footer.is_empty() { 0. } else { 64. },
                        0.,
                        0.,
                        0.,
                    ))
                    .height(if footer.is_empty() {
                        Size::percent(80.)
                    } else {
                        Size::flex(1.)
                    })
                    .child(
                        match owned.filter(|group| group.kind == api::CosmeticType::Pet) {
                            Some(pet) => pet_thumbnail(data, data.pick_bundles(pet), true),
                            None => LookThumb {
                                solo: false,
                                uuid: data.uuid.clone(),
                                skin,
                                cape,
                                cosmetics,
                                emote,
                                particle_color,
                                yaw: if show_back { BACK_YAW } else { FRONT_YAW },
                                zoom: 1.0,
                                interactive: true,
                            }
                            .into_element(),
                        },
                    ),
            )
            .child(overlay)
            .maybe_child((!footer.is_empty()).then(|| {
                rect()
                    .vertical()
                    .width(Size::fill())
                    .padding(Gaps::new_all(12.))
                    .spacing(8.)
                    .children(footer)
            }))
    }
}

const COLOR_ROWS: f32 = 3.;
const COLOR_ROW_HEIGHT: f32 = 44.;

/// Pickers for the palette slots the picked cosmetics let players recolor
#[derive(PartialEq)]
struct ColorEditor {
    account: Uuid,
    name: String,
    aura: bool,
    cosmetics: Vec<(i32, CosmeticBundleKeys)>,
    saved: Option<SavedColors>,
    error: Option<String>,
    busy: bool,
    shared: Shared,
}

impl Component for ColorEditor {
    fn render(&self) -> impl IntoElement {
        // A pick is one cosmetic, or one for each hand
        let keys = |index: usize| self.cosmetics.get(index).map(|(_, keys)| keys.clone());
        let bundles = [use_cosmetic_bundle(keys(0)), use_cosmetic_bundle(keys(1))];
        let cosmetics: Vec<(i32, Vec<ColorSlot>)> = self
            .cosmetics
            .iter()
            .zip(&bundles)
            .filter_map(|((id, _), query)| {
                let mut slots = settled_or_loading(query)?.engine?.color_slots();
                // The particle color picker covers it
                slots.retain(|slot| !self.aura || slot.id != AURA_SLOT);
                Some((*id, slots))
            })
            .filter(|(_, slots)| !slots.is_empty())
            .collect();
        let Some((first, _)) = cosmetics.first() else {
            return rect().into_element();
        };

        let panel = rect()
            .vertical()
            .width(Size::fill())
            .padding(Gaps::new_all(10.))
            .spacing(8.)
            .corner_radius(rounded(12.))
            .background(colors::component_bg())
            .border(border_all_color(1., colors::component_border()));
        let note = |text: String| {
            label()
                .text(text)
                .font_size(text_size(12.))
                .color(colors::fg_secondary())
        };
        let Some(saved) = &self.saved else {
            let text = self.error.clone();
            return panel
                .child(note(text.unwrap_or_else(|| {
                    t("zuchito.wardrobe.colors.loading").into()
                })))
                .into_element();
        };

        let targets: Vec<(i32, Vec<String>)> = cosmetics
            .iter()
            .map(|(id, slots)| (*id, slots.iter().map(|slot| slot.id.clone()).collect()))
            .collect();
        let has_saved = targets.iter().any(|(id, slots)| {
            let palette = saved.palettes.get(id);
            palette.is_some_and(|palette| palette.keys().any(|slot| slots.contains(slot)))
        });
        let active = saved.active.contains(first);
        let apply = {
            let (account, aura, name) = (self.account, self.aura, self.name.clone());
            let shared = self.shared;
            EventHandler::new(move |edit: ColorEdit| {
                let action = WardrobeAction::CosmeticColors {
                    account,
                    cosmetics: targets.clone(),
                    aura,
                    edit,
                    name: name.clone(),
                };
                perform(shared.action, shared.status, action);
            })
        };

        let mut rows: Vec<(i32, &ColorSlot)> = Vec::new();
        for (id, slots) in &cosmetics {
            for slot in slots {
                if rows.iter().all(|(_, other)| other.id != slot.id) {
                    rows.push((*id, slot));
                }
            }
        }
        let height = (rows.len() as f32).min(COLOR_ROWS) * COLOR_ROW_HEIGHT;
        // Room for the scrollbar
        let gutter = if rows.len() as f32 > COLOR_ROWS {
            14.
        } else {
            0.
        };
        let rows = rows.into_iter().map(|(id, slot)| {
            let custom = saved.worn(id).get(&slot.id).map(|rgb| *rgb as u32);
            let rgb = custom.unwrap_or(slot.rgb);
            let shown = Color::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8);
            let (apply, slot_id, busy) = (apply.clone(), slot.id.clone(), self.busy);
            rect()
                .key((id, slot.id.clone()))
                .horizontal()
                .width(Size::fill())
                .height(Size::px(COLOR_ROW_HEIGHT))
                .content(Content::Flex)
                .cross_align(Alignment::Center)
                .spacing(8.)
                .child(
                    note(slot.name.clone())
                        .width(Size::flex(1.))
                        .max_lines(1)
                        .text_overflow(TextOverflow::Ellipsis),
                )
                .child(
                    ColorPicker::new(shown, |_| {}).on_close(move |picked: Color| {
                        let picked = (u32::from(picked.r()) << 16)
                            | (u32::from(picked.g()) << 8)
                            | u32::from(picked.b());
                        if picked != rgb && !busy {
                            apply.call(ColorEdit::Slot(slot_id.clone(), picked as i32));
                        }
                    }),
                )
                .into_element()
        });

        let (toggle, reset) = (apply.clone(), apply.clone());
        panel
            .child(
                rect()
                    .horizontal()
                    .width(Size::fill())
                    .content(Content::Flex)
                    .cross_align(Alignment::Center)
                    .spacing(8.)
                    .child(note(t("zuchito.wardrobe.colors.title").into()).width(Size::flex(1.)))
                    // Hiding an aura's palette would hide its particle color too
                    .maybe_child((has_saved && !self.aura).then(|| {
                        Button::new()
                            .ghost()
                            .small()
                            .enabled(!self.busy)
                            .on_press(move |_| toggle.call(ColorEdit::Active(!active)))
                            .text(if active {
                                t("zuchito.wardrobe.colors.use_original")
                            } else {
                                t("zuchito.wardrobe.colors.use_custom")
                            })
                    }))
                    .maybe_child(has_saved.then(|| {
                        Button::new()
                            .ghost()
                            .small()
                            .enabled(!self.busy)
                            .on_press(move |_| reset.call(ColorEdit::Reset))
                            .text(t("zuchito.common.reset"))
                    })),
            )
            .child(
                ScrollArea::new()
                    .width(Size::fill())
                    .height(Size::px(height))
                    .child(
                        rect()
                            .vertical()
                            .width(Size::fill())
                            .padding(Gaps::new(0., gutter, 0., 0.))
                            .children(rows),
                    ),
            )
            .into_element()
    }
}

#[derive(PartialEq)]
struct VariantChip {
    text: String,
    selected: bool,
    on_press: EventHandler<()>,
}

impl Component for VariantChip {
    fn render(&self) -> impl IntoElement {
        let mut hovered = use_state(|| false);
        let on_press = self.on_press.clone();

        rect()
            .height(Size::px(28.))
            .padding(Gaps::new_symmetric(0., 10.))
            .main_align(Alignment::Center)
            .corner_radius(rounded(6.))
            .background(if self.selected {
                colors::brand()
            } else {
                colors::component_bg()
            })
            .border(border_all_color(
                1.,
                if *hovered.read() && !self.selected {
                    colors::component_border_hover()
                } else {
                    colors::component_border()
                },
            ))
            .cursor(CursorIcon::Pointer)
            .on_pointer_enter(move |_| hovered.set(true))
            .on_pointer_leave(move |_| hovered.set(false))
            .on_press(move |_| on_press.call(()))
            .child(
                label()
                    .text(self.text.clone())
                    .max_lines(1)
                    .font_size(text_size(12.))
                    .font_weight(FontWeight::MEDIUM)
                    .color(if self.selected {
                        colors::on_brand()
                    } else {
                        colors::fg_secondary()
                    }),
            )
    }
}

#[derive(PartialEq)]
pub(super) struct HistoryList {
    pub account: Uuid,
}

impl Component for HistoryList {
    fn render(&self) -> impl IntoElement {
        let query = use_transactions(self.account);
        let transactions = settled_or_loading(&query);
        let error = query_error(&query);

        let body = match (&transactions, &error) {
            (None, Some(error)) => centered_block(error),
            (None, None) if query_is_loading(&query) => {
                centered_block(t("zuchito.wardrobe.history.loading"))
            }
            (Some(list), _) if list.is_empty() => {
                centered_block(t("zuchito.wardrobe.history.empty"))
            }
            (Some(list), _) => rect()
                .vertical()
                .width(Size::fill())
                .spacing(9.)
                .children(list.iter().map(|tx| {
                    let (status, color) = status_style(&tx.status);
                    rect()
                        .horizontal()
                        .width(Size::fill())
                        .content(Content::Flex)
                        .cross_align(Alignment::Center)
                        .padding(Gaps::new_symmetric(10., 13.))
                        .spacing(13.)
                        .corner_radius(rounded(8.))
                        .border(border_all_color(1., colors::component_border()))
                        .child(
                            rect()
                                .vertical()
                                .width(Size::flex(1.0))
                                .child(
                                    label()
                                        .text(tf("zuchito.wardrobe.history.order", &[&tx.id]))
                                        .font_size(text_size(14.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .color(colors::fg_primary()),
                                )
                                .child(
                                    label()
                                        .text(provider_name(&tx.provider))
                                        .font_size(text_size(12.))
                                        .color(colors::fg_secondary()),
                                ),
                        )
                        .maybe_child(tx.amount_minor.map(|minor| {
                            let amount = minor as f32 / 100.;
                            let text = match tx.currency.as_deref() {
                                Some(currency) if !currency.eq_ignore_ascii_case("usd") => {
                                    format!("{amount:.2} {}", currency.to_uppercase())
                                }
                                _ => money(amount),
                            };
                            label()
                                .text(text)
                                .font_size(text_size(14.))
                                .font_weight(FontWeight::MEDIUM)
                                .color(colors::fg_primary())
                        }))
                        .child(
                            label()
                                .text(status)
                                .font_size(text_size(12.))
                                .font_weight(FontWeight::MEDIUM)
                                .color(color),
                        )
                        .into_element()
                }))
                .into_element(),
            _ => centered_block(t("zuchito.wardrobe.history.loading")),
        };

        panel_box()
            .width(Size::fill())
            .min_height(Size::px(400.))
            .padding(Gaps::new_all(18.))
            .child(body)
    }
}

fn provider_name(provider: &str) -> String {
    match provider {
        "stripe" => "Stripe".into(),
        "paynow" => "PayNow".into(),
        "ingame" => t("zuchito.wardrobe.history.provider.ingame").into(),
        "admin_grant" => t("zuchito.wardrobe.history.provider.admin_grant").into(),
        _ => t("zuchito.wardrobe.history.unknown").into(),
    }
}

fn status_style(status: &str) -> (String, Color) {
    let muted = colors::fg_secondary();
    match status {
        "completed" => (
            t("zuchito.wardrobe.history.status.completed").into(),
            colors::success(),
        ),
        "pending" => (
            t("zuchito.wardrobe.history.status.pending").into(),
            colors::code_warn(),
        ),
        "failed" => (
            t("zuchito.wardrobe.history.status.failed").into(),
            colors::danger(),
        ),
        "refunded" => (
            t("zuchito.wardrobe.history.status.refunded").into(),
            muted,
        ),
        "partially_refunded" => (
            t("zuchito.wardrobe.history.status.partially_refunded").into(),
            muted,
        ),
        "chargeback" => (
            t("zuchito.wardrobe.history.status.chargeback").into(),
            muted,
        ),
        _ => (t("zuchito.wardrobe.history.unknown").into(), muted),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SkinSource {
    Username,
    Url,
    File,
}

#[derive(PartialEq)]
struct AddSkinPanel {
    account: Uuid,
    offline: bool,
    busy: bool,
    shared: Shared,
    on_close: EventHandler<()>,
}

impl Component for AddSkinPanel {
    fn render(&self) -> impl IntoElement {
        let shared = self.shared;
        let source = use_state(|| SkinSource::Username);
        let username = use_state(String::new);
        let url = use_state(String::new);
        let name = use_state(String::new);
        let mut file = use_state(|| None::<PathBuf>);
        let slim = use_state(|| false);
        let mut message = use_state(|| None::<String>);

        let mut skin_drop = dropped_skin();
        let incoming = skin_drop.read().clone();
        use_side_effect_with_deps(&incoming, move |incoming| {
            if let Some(path) = incoming {
                let mut source = source;
                source.set(SkinSource::File);
                file.set(Some(path.clone()));
                skin_drop.set(None);
            }
        });

        let account = self.account;
        let close = self.on_close.clone();
        let done = self.on_close.clone();
        let picked = *source.read();

        use_side_effect_with_deps(&picked, move |_| message.set(None));

        let submit = EventHandler::new(move |()| {
            let custom_name: String = name.read().trim().chars().take(64).collect();
            let custom_name = custom_name.trim().to_string();
            let custom_name = (!custom_name.is_empty()).then_some(custom_name);
            let keys = match *source.read() {
                SkinSource::Username => {
                    let username = username.read().trim().to_string();
                    if username.is_empty() {
                        message.set(Some(t("zuchito.wardrobe.add_skin.error.username").into()));
                        return;
                    }
                    WardrobeAction::AddSkinUsername { account, username }
                }
                SkinSource::Url => {
                    let url = url.read().trim().to_string();
                    if !url.starts_with("http://") && !url.starts_with("https://") {
                        message.set(Some(t("zuchito.wardrobe.add_skin.error.url").into()));
                        return;
                    }
                    WardrobeAction::AddSkinUrl {
                        account,
                        url,
                        slim: *slim.read(),
                        name: custom_name,
                    }
                }
                SkinSource::File => {
                    let Some(path) = file.read().clone() else {
                        message.set(Some(t("zuchito.wardrobe.add_skin.error.file").into()));
                        return;
                    };
                    WardrobeAction::AddSkinFile {
                        account,
                        path,
                        slim: *slim.read(),
                        name: custom_name,
                    }
                }
            };
            message.set(None);
            let done = done.clone();
            perform_then(shared.action, shared.status, keys, move || {
                if message.try_peek().is_some() {
                    done.call(());
                }
            });
        });

        let mut body = rect().vertical().width(Size::fill()).spacing(12.);

        body = match picked {
            SkinSource::Username => body.child(
                TextInput::new(username)
                    .placeholder(t("zuchito.wardrobe.add_skin.username_placeholder"))
                    .compact()
                    .width(Size::fill()),
            ),
            SkinSource::Url => body.child(
                TextInput::new(url)
                    .placeholder(t("zuchito.wardrobe.add_skin.url_placeholder"))
                    .compact()
                    .width(Size::fill()),
            ),
            SkinSource::File => {
                let chosen = file
                    .read()
                    .as_ref()
                    .and_then(|path| path.file_name())
                    .map(|name| name.to_string_lossy().to_string());
                body.child(
                    rect()
                        .horizontal()
                        .width(Size::fill())
                        .content(Content::Flex)
                        .cross_align(Alignment::Center)
                        .spacing(10.)
                        .child(
                            Button::new()
                                .secondary()
                                .on_press(move |_| {
                                    spawn(async move {
                                        if let Some(handle) = rfd::AsyncFileDialog::new()
                                            .set_title(t("zuchito.wardrobe.add_skin.dialog"))
                                            .add_filter(
                                                t("zuchito.wardrobe.add_skin.png_filter"),
                                                &["png"],
                                            )
                                            .pick_file()
                                            .await
                                        {
                                            file.set(Some(handle.path().to_path_buf()));
                                        }
                                    });
                                })
                                .child(Icon::new(IconType::Folder).size(14.))
                                .text(t("zuchito.wardrobe.add_skin.choose_file")),
                        )
                        .child(
                            label()
                                .text(chosen.unwrap_or_else(|| {
                                    t("zuchito.wardrobe.add_skin.no_file").into()
                                }))
                                .width(Size::flex(1.0))
                                .max_lines(1)
                                .text_overflow(TextOverflow::Ellipsis)
                                .font_size(text_size(12.))
                                .color(colors::fg_secondary()),
                        ),
                )
            }
        };

        if picked != SkinSource::Username {
            body = body
                .child(
                    TextInput::new(name)
                        .placeholder(t("zuchito.wardrobe.add_skin.name_placeholder"))
                        .compact()
                        .width(Size::fill()),
                )
                .child(
                    SegmentedControl::new(slim)
                        .segment(Segment::new(false).label(t("zuchito.wardrobe.skins.classic")))
                        .segment(Segment::new(true).label(t("zuchito.wardrobe.skins.slim"))),
                );
        }

        let _ = self.offline;
        let note = match picked {
            SkinSource::Username => t("zuchito.wardrobe.add_skin.note.username"),
            _ => t("zuchito.wardrobe.add_skin.note.upload"),
        };

        wardrobe_panel()
            .vertical()
            .width(Size::fill())
            .height(Size::fill())
            .padding(Gaps::new_all(16.))
            .spacing(12.)
            .child(
                rect()
                    .horizontal()
                    .width(Size::fill())
                    .content(Content::Flex)
                    .cross_align(Alignment::Center)
                    .child(
                        label()
                            .text(t("zuchito.wardrobe.skins.add"))
                            .width(Size::flex(1.0))
                            .font_size(text_size(16.))
                            .font_weight(FontWeight::MEDIUM)
                            .color(colors::fg_primary()),
                    )
                    .child(
                        Button::new()
                            .secondary()
                            .icon()
                            .tooltip(t("zuchito.common.close"))
                            .on_press(move |_| close.call(()))
                            .child(Icon::new(IconType::XClose).size(14.)),
                    ),
            )
            .child(
                SegmentedControl::new(source)
                    .segment(
                        Segment::new(SkinSource::Username)
                            .icon(IconType::Users01)
                            .label(t("zuchito.wardrobe.add_skin.source.username")),
                    )
                    .segment(
                        Segment::new(SkinSource::Url)
                            .icon(IconType::Link03)
                            .label(t("zuchito.wardrobe.add_skin.source.url")),
                    )
                    .segment(
                        Segment::new(SkinSource::File)
                            .icon(IconType::Folder)
                            .label(t("zuchito.wardrobe.add_skin.source.file")),
                    ),
            )
            .child(body)
            .child(
                label()
                    .text(message.read().clone().unwrap_or_else(|| note.to_string()))
                    .width(Size::fill())
                    .font_size(text_size(12.))
                    .color(colors::fg_secondary()),
            )
            .maybe_child(status_text(&shared.status.read().clone()))
            .child(
                Button::new()
                    .primary()
                    .width(Size::fill())
                    .enabled(!self.busy)
                    .on_press(move |_| submit.call(()))
                    .child(Icon::new(IconType::Plus).size(14.))
                    .text(t("zuchito.wardrobe.skins.add")),
            )
    }
}

fn faces_back(picked: Option<&Selection>, owned: Option<api::CosmeticType>) -> bool {
    matches!(picked, Some(Selection::MojangCape(_)))
        || owned.is_some_and(|kind| BACK_VIEW_TYPES.contains(&kind))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_picked_faces_front() {
        assert!(!faces_back(None, None));
    }

    #[test]
    fn back_items_face_back() {
        assert!(faces_back(Some(&Selection::MojangCape("a".into())), None));
        for kind in BACK_VIEW_TYPES {
            assert!(faces_back(Some(&Selection::Shop(1)), Some(kind)));
        }
    }

    #[test]
    fn other_picks_face_front() {
        assert!(!faces_back(Some(&Selection::Shop(1)), Some(api::CosmeticType::Hat)));
        assert!(!faces_back(Some(&Selection::Skin(1)), None));
        assert!(!faces_back(Some(&Selection::Emote(1)), None));
    }
}
