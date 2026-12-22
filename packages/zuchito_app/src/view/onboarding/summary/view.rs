use freya::prelude::*;
use freya::router::RouterContext;

use crate::components::{ART_PREVIEW_EDGE, DynamicArt, IconType, ScrollArea};
use crate::hooks::ClusterBundles;
use crate::i18n::{t, tf};
use crate::routes::Route;
use crate::theme::{colors, rounded, text_size};
use crate::ui::border_all_color;
use crate::view::onboarding::{
    onboarding_fill_page, onboarding_footer, onboarding_illustration, onboarding_primary_button,
    onboarding_secondary_button, onboarding_slide, step_heading,
};

pub(super) struct SummaryView<'a> {
    pub items: &'a [ClusterBundles],
    pub selected: &'a std::collections::HashSet<String>,
    pub language: &'a str,
    pub theme: String,
    pub reduce_motion: bool,
    pub parallax: bool,
    pub account_name: String,
    pub migration: Option<(String, String, String)>,
    pub ready: bool,
    /// A run is in flight both buttons stay down until it settles
    pub finishing: bool,
    pub failure: Option<String>,
}

pub(super) fn summary_view(
    view: SummaryView<'_>,
    on_finish: impl FnMut(Event<PressEventData>) + 'static,
    on_continue: impl FnMut(Event<PressEventData>) + 'static,
) -> impl IntoElement {
    let SummaryView {
        items,
        selected,
        language,
        theme,
        reduce_motion,
        parallax,
        account_name,
        migration,
        ready,
        finishing,
        failure,
    } = view;

    let version_rows: Vec<Element> = items
        .iter()
        .map(|cb| {
            let prefix = format!("{}|", cb.cluster.id);
            let count = selected.iter().filter(|k| k.starts_with(&prefix)).count();
            summary_line(
                &cb.cluster.mc_version,
                &if count == 1 {
                    tf("zuchito.onboarding.summary.packages.count.one", &[&count])
                } else {
                    tf(
                        "zuchito.onboarding.summary.packages.count.other",
                        &[&count],
                    )
                },
            )
        })
        .collect();

    let migration_section: Element = match migration {
        Some((source, folder, target)) => {
            let mut rows = vec![
                summary_line(t("zuchito.onboarding.summary.migration.from"), &source),
                summary_line(t("zuchito.onboarding.summary.migration.files"), &folder),
            ];
            if !target.is_empty() {
                rows.push(summary_line(
                    t("zuchito.onboarding.summary.migration.destination"),
                    &target,
                ));
            }
            summary_section(
                t("zuchito.onboarding.summary.migration.title"),
                None,
                rows,
            )
            .into_element()
        }
        None => rect().into_element(),
    };

    let failed = failure.is_some();

    let content = rect()
        .vertical()
        .width(Size::fill())
        .height(Size::flex(1.0))
        .content(Content::Flex)
        .spacing(20.)
        .child(step_heading(
            t("zuchito.onboarding.summary.title"),
            t("zuchito.onboarding.summary.subtitle"),
        ))
        .child(
            ScrollArea::new()
                .width(Size::fill())
                .height(Size::flex(1.0))
                .spacing(20.)
                .child(summary_section(
                    t("zuchito.onboarding.summary.general.title"),
                    None,
                    vec![
                        summary_line(t("zuchito.onboarding.summary.general.language"), language),
                        summary_line(
                            t("zuchito.onboarding.summary.general.account"),
                            &account_name,
                        ),
                    ],
                ))
                .child(migration_section)
                .child(summary_section(
                    t("zuchito.onboarding.summary.accessibility.title"),
                    None,
                    vec![
                        summary_line(
                            t("zuchito.onboarding.summary.accessibility.theme"),
                            &theme,
                        ),
                        summary_line(
                            t("zuchito.onboarding.summary.accessibility.animations"),
                            if reduce_motion {
                                t("zuchito.common.off")
                            } else {
                                t("zuchito.common.on")
                            },
                        ),
                        summary_line(
                            t("zuchito.onboarding.summary.accessibility.parallax"),
                            if parallax {
                                t("zuchito.common.on")
                            } else {
                                t("zuchito.common.off")
                            },
                        ),
                    ],
                ))
                .child(summary_section(
                    t("zuchito.onboarding.summary.packages.title"),
                    Some(t("zuchito.onboarding.summary.packages.note")),
                    if version_rows.is_empty() {
                        vec![summary_line(
                            t("zuchito.onboarding.summary.packages.empty"),
                            "",
                        )]
                    } else {
                        version_rows
                    },
                )),
        )
        .maybe_child(failure.map(|reason| failure_notice(&reason)));

    let footer = onboarding_footer()
        .child(if failed {
            onboarding_secondary_button(
                t("zuchito.onboarding.summary.continue_anyway"),
                176.,
                ready && !finishing,
                None,
                on_continue,
            )
        } else {
            onboarding_secondary_button(
                t("zuchito.common.back"),
                116.,
                !finishing,
                None,
                move |_| {
                    let _ = RouterContext::get().replace(Route::OnboardingPreferences {});
                },
            )
        })
        .child(onboarding_primary_button(
            if failed {
                t("zuchito.common.try_again")
            } else {
                t("zuchito.onboarding.summary.finish")
            },
            156.,
            ready && !finishing,
            Some(if failed {
                IconType::RefreshCw01
            } else {
                IconType::Check
            }),
            on_finish,
        ));

    rect()
        .vertical()
        .width(Size::fill())
        .height(Size::fill())
        .content(Content::Flex)
        .child(onboarding_slide(onboarding_fill_page(
            onboarding_illustration(IconType::OnboardingComplete),
            content,
            footer,
        )))
        .child(prefetch_art(items))
}

fn failure_notice(reason: &str) -> Element {
    rect()
        .vertical()
        .width(Size::fill())
        .spacing(4.)
        .padding(Gaps::new_all(14.))
        .corner_radius(rounded(12.))
        .background(colors::danger().with_a(26))
        .border(border_all_color(1., colors::danger().with_a(128)))
        .child(
            label()
                .text(t("zuchito.onboarding.summary.failure.title"))
                .font_size(text_size(14.))
                .font_weight(FontWeight::SEMI_BOLD)
                .color(colors::fg_primary()),
        )
        .child(
            label()
                .text(tf(
                    "zuchito.onboarding.summary.failure.description",
                    &[&reason.trim_end_matches('.')],
                ))
                .font_size(text_size(11.))
                .color(colors::fg_secondary()),
        )
        .into_element()
}

fn prefetch_art(items: &[ClusterBundles]) -> impl IntoElement {
    rect()
        .horizontal()
        .width(Size::fill())
        .height(Size::px(1.))
        .overflow(Overflow::Clip)
        .opacity(0.)
        .interactive(false)
        .children(items.iter().map(|cb| {
            rect()
                .width(Size::px(1.))
                .height(Size::px(1.))
                .child(DynamicArt::for_cluster(&cb.cluster).max_edge(ART_PREVIEW_EDGE))
                .into_element()
        }))
        .into_element()
}

fn summary_section(title: &str, note: Option<&str>, rows: Vec<Element>) -> impl IntoElement {
    rect()
        .vertical()
        .width(Size::fill())
        .spacing(8.)
        .child(
            label()
                .text(title.to_string())
                .font_size(text_size(13.))
                .font_weight(FontWeight::SEMI_BOLD)
                .color(colors::fg_secondary()),
        )
        .maybe_child(note.map(|text| {
            label()
                .text(text.to_string())
                .font_size(text_size(11.))
                .color(colors::fg_secondary())
                .into_element()
        }))
        .child(
            rect()
                .vertical()
                .width(Size::fill())
                .corner_radius(rounded(14.))
                .overflow(Overflow::Clip)
                .background(colors::card())
                .border(border_all_color(1., colors::component_border()))
                .padding(Gaps::new_symmetric(4., 4.))
                .children(rows),
        )
        .into_element()
}

fn summary_line(label_text: &str, value: &str) -> Element {
    rect()
        .horizontal()
        .width(Size::fill())
        .content(Content::Flex)
        .cross_align(Alignment::Center)
        .padding(Gaps::new_symmetric(11., 14.))
        .child(
            rect().width(Size::flex(1.0)).child(
                label()
                    .text(label_text.to_string())
                    .font_size(text_size(14.))
                    .color(colors::fg_primary()),
            ),
        )
        .child(
            label()
                .text(value.to_string())
                .font_size(text_size(14.))
                .font_weight(FontWeight::MEDIUM)
                .color(colors::fg_primary()),
        )
        .into_element()
}
