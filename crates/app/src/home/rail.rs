//! The rail on the left: where to go, folders, tags, and the look of the app.

use gpui_kit::{
    component::{ActiveTheme as _, menu::ContextMenuExt as _, scroll::ScrollableElement as _},
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Icon;
use nexmap_model::Id;

use super::{
    data::{Filter, When, grouped},
    menu::item,
    pieces::{
        SERIES, dot, focus_ring, icon_button, key, keys, mark_tile, mono, segment, series_word, tag_colour,
        tip,
    },
    view::{DragLabel, Dragged, DraggedFolder, Home, Load, Page},
};
use crate::{assets::icon, intro::Look, motion::Mark, theme::Signal, ui::eyebrow};

/// What a tag's colour is called, in the order of the kit's series.
const COLOURS: [&str; 8] = ["Blue", "Orange", "Green", "Amber", "Pink", "Forest", "Violet", "Red"];

impl Home {
    pub(super) fn render_rail(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let late = self
            .data
            .tasks
            .iter()
            .filter(|t| matches!(When::of(t, self.clock.today), When::Overdue | When::Today))
            .count();
        let ready = self.load == Load::Ready;
        div()
            .id("rail")
            .role(gpui_kit::Role::Navigation)
            .aria_label("Library")
            .w(px(Self::rail_width(window)))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .bg(cx.theme().sidebar)
            .border_r_1()
            .border_color(cx.theme().sidebar_border)
            .child(
                div()
                    .h(px(76.))
                    .flex_none()
                    .px_6()
                    .flex()
                    .items_center()
                    .gap_2p5()
                    .child(mark_tile(32., cx))
                    .child(
                        div().min_w_0().child(div().font_weight(FontWeight::SEMIBOLD).child("NexMap")).child(
                            div()
                                .text_xs()
                                .truncate()
                                .text_color(cx.theme().muted_foreground)
                                .child("On this computer only"),
                        ),
                    ),
            )
            .child(
                div().px_3().pb_2().child(
                    div()
                        .id("search")
                        .debug_selector(|| "search".into())
                        .role(gpui_kit::Role::Button)
                        .aria_label("Search everything")
                        .tab_index(0)
                        .h(px(38.))
                        .px_3()
                        .flex()
                        .items_center()
                        .gap_2p5()
                        .border_1()
                        .border_color(cx.theme().border)
                        .rounded(cx.theme().radius)
                        .bg(cx.theme().muted.opacity(0.6))
                        .text_color(cx.theme().muted_foreground)
                        .hover(|s| s.border_color(cx.theme().muted_foreground.opacity(0.5)))
                        .focus_visible(|s| focus_ring(s, cx))
                        .child(icon(Icon::Search).size(px(16.)))
                        .child(div().flex_1().child("Search\u{2026}"))
                        .child(keys("secondary-k", cx))
                        .on_click(cx.listener(|this, _, window, cx| this.search(window, cx))),
                ),
            )
            .child(
                div()
                    .px_3()
                    .flex_none()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(self.place(
                        "nav-overview",
                        Icon::Dashboard,
                        "Overview",
                        None,
                        false,
                        Page::Overview,
                        cx,
                    ))
                    .child(
                        self.place(
                            "nav-projects",
                            Icon::Topology,
                            "All projects",
                            ready.then_some(self.data.projects.len()),
                            false,
                            Page::Projects,
                            cx,
                        )
                        .drag_over::<Dragged>(|s, _, _, cx| s.bg(cx.theme().accent))
                        .on_drop(cx.listener(|this, dragged: &Dragged, _, cx| {
                            this.move_to(dragged.0.clone(), None, cx);
                        }))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.narrow(|f| *f = Filter { sort: f.sort, ..Default::default() }, window, cx);
                        })),
                    )
                    .child(self.place(
                        "nav-tasks",
                        Icon::Tasks,
                        "Tasks",
                        (late > 0).then_some(late),
                        true,
                        Page::Tasks,
                        cx,
                    ))
                    .child(self.place(
                        "nav-trash",
                        Icon::Trash,
                        "Trash",
                        (!self.data.trashed.is_empty()).then_some(self.data.trashed.len()),
                        false,
                        Page::Trash,
                        cx,
                    )),
            )
            .child(
                div().flex_1().min_h_0().mt_4().border_t_1().border_color(cx.theme().sidebar_border).child(
                    div()
                        .id("rail-lists")
                        .size_full()
                        .px_3()
                        .pt_3()
                        .pb_4()
                        .flex()
                        .flex_col()
                        .overflow_y_scrollbar()
                        .child(self.render_folders(cx))
                        .child(self.render_tags(cx)),
                ),
            )
            .child(self.render_looks(cx))
    }

    #[allow(clippy::too_many_arguments)]
    fn place(
        &self,
        id: &'static str,
        glyph: Icon,
        label: &'static str,
        count: Option<usize>,
        urgent: bool,
        page: Page,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let here = self.page == page
            && (page != Page::Projects || (self.filter.folder.is_none() && self.filter.tag.is_none()));
        let ink = cx.theme().foreground;
        div()
            .id(id)
            .debug_selector(move || id.into())
            .role(gpui_kit::Role::Link)
            .aria_label(match count {
                Some(n) => format!("{label}, {n}"),
                None => label.into(),
            })
            .aria_selected(here)
            .tab_index(0)
            .h(px(36.))
            .px_3()
            .flex()
            .items_center()
            .gap_2p5()
            .rounded(cx.theme().radius)
            .border_1()
            .border_color(cx.theme().sidebar.opacity(0.))
            .text_color(cx.theme().sidebar_foreground)
            .when(here, |el| {
                el.bg(cx.theme().primary)
                    .text_color(cx.theme().primary_foreground)
                    .font_weight(FontWeight::MEDIUM)
            })
            .when(!here, |el| el.hover(|s| s.bg(cx.theme().muted).text_color(ink)))
            .focus_visible(|s| focus_ring(s, cx))
            .child(icon(glyph).size(px(16.)))
            .child(div().flex_1().child(label))
            .when_some(count, |el, n| {
                if urgent {
                    let amber = Hsla::from(rgb(0xff9f0a));
                    el.child(
                        div()
                            .min_w(px(20.))
                            .h(px(18.))
                            .px_1p5()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .bg(amber)
                            .text_color(rgb(0x141414))
                            .text_size(px(11.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(grouped(n)),
                    )
                } else {
                    el.child(mono(grouped(n)).when(!here, |el| el.text_color(cx.theme().muted_foreground)))
                }
            })
            // The projects row clears the filter as well, so it has its own.
            .when(page != Page::Projects, |el| {
                el.on_click(cx.listener(move |this, _, window, cx| this.show(page, window, cx)))
            })
    }

    fn heading(
        &self,
        label: &'static str,
        id: &'static str,
        hint: &'static str,
        act: fn(&mut Self, &mut Window, &mut Context<Self>),
        cx: &mut Context<Self>,
    ) -> Div {
        div()
            .h(px(28.))
            .flex_none()
            .pl_3()
            .pr_1()
            .flex()
            .items_center()
            .justify_between()
            .child(eyebrow(label, cx))
            .child(
                icon_button(id, Icon::Plus, hint)
                    .on_click(cx.listener(move |this, _, window, cx| act(this, window, cx))),
            )
    }

    /// The look every folder and tag row shares.
    fn row(&self, id: SharedString, here: bool, cx: &App) -> Stateful<Div> {
        let selector = id.to_string();
        div()
            .id(id)
            .debug_selector(move || selector)
            .role(gpui_kit::Role::TreeItem)
            .aria_selected(here)
            .tab_index(0)
            .h(px(30.))
            .flex_none()
            .pr_3()
            .flex()
            .items_center()
            .gap_2()
            .rounded(cx.theme().radius)
            .border_1()
            .border_color(cx.theme().sidebar.opacity(0.))
            .text_color(cx.theme().sidebar_foreground)
            .when(here, |el| {
                el.bg(cx.theme().primary)
                    .text_color(cx.theme().primary_foreground)
                    .font_weight(FontWeight::MEDIUM)
            })
            .when(!here, |el| el.hover(|s| s.bg(cx.theme().muted)))
            .focus_visible(|s| focus_ring(s, cx))
    }

    fn render_folders(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let home = cx.weak_entity();
        let rows: Vec<_> = self
            .data
            .tree(&self.closed)
            .into_iter()
            .map(|branch| {
                let folder = branch.folder.clone();
                let here = self.page == Page::Projects && self.filter.folder.as_ref() == Some(&folder.id);
                let id = folder.id.clone();
                let toggle = {
                    let id = id.clone();
                    cx.listener(move |this: &mut Self, _: &ClickEvent, _, cx| {
                        cx.stop_propagation();
                        if !this.closed.remove(&id) {
                            this.closed.insert(id.clone());
                        }
                        cx.notify();
                    })
                };
                let (over, home) = (id.clone(), home.clone());
                self.row(key("folder", &id), here, cx)
                    .aria_label(format!("{}, {}", folder.name, folder.projects))
                    .aria_level(branch.depth + 1)
                    .when(branch.parent, |el| el.aria_expanded(branch.open))
                    .pl(px(4. + branch.depth as f32 * 14.))
                    .child(div().id("fold").size(px(16.)).flex().items_center().justify_center().when(
                        branch.parent,
                        |el| {
                            el.child(
                                icon(if branch.open { Icon::ChevronDown } else { Icon::ChevronRight })
                                    .size(px(12.)),
                            )
                            .tooltip(tip(if branch.open { "Close the folder" } else { "Open the folder" }))
                            .on_click(toggle)
                        },
                    ))
                    .child(
                        icon(if here || branch.open && branch.parent {
                            Icon::FolderOpen
                        } else {
                            Icon::Folder
                        })
                        .size(px(15.)),
                    )
                    .child(div().flex_1().min_w_0().truncate().child(folder.name.clone()))
                    .child(
                        mono(grouped(folder.projects as usize))
                            .when(!here, |el| el.text_color(cx.theme().muted_foreground)),
                    )
                    .on_drag(DraggedFolder(id.clone(), folder.name.clone().into()), |dragged, _, _, cx| {
                        cx.new(|_| DragLabel(dragged.1.clone()))
                    })
                    .drag_over::<Dragged>(|s, _, _, cx| {
                        s.bg(Signal::of(cx).spark.opacity(0.14)).border_color(Signal::of(cx).spark)
                    })
                    .drag_over::<DraggedFolder>(move |s, dragged, _, cx| {
                        if dragged.0 == over { s } else { s.border_color(Signal::of(cx).spark) }
                    })
                    .on_drop({
                        let id = id.clone();
                        cx.listener(move |this, dragged: &Dragged, _, cx| {
                            this.move_to(dragged.0.clone(), Some(id.clone()), cx);
                        })
                    })
                    .on_drop({
                        let id = id.clone();
                        cx.listener(move |this, dragged: &DraggedFolder, _, cx| {
                            this.move_folder(dragged.0.clone(), Some(id.clone()), cx);
                        })
                    })
                    .on_click({
                        let id = id.clone();
                        cx.listener(move |this, _, window, cx| {
                            this.narrow(
                                |f| {
                                    *f = Filter {
                                        folder: Some(id.clone()),
                                        sort: f.sort,
                                        ..Default::default()
                                    }
                                },
                                window,
                                cx,
                            );
                        })
                    })
                    .context_menu(move |menu, _, _| {
                        let id = id.clone();
                        let (inside, rename, top, gone) = (id.clone(), id.clone(), id.clone(), id);
                        menu.item(
                            item("New folder inside\u{2026}", &home, move |home, window, cx| {
                                home.ask_folder(Some(inside.clone()), window, cx);
                            })
                            .icon(icon(Icon::Plus)),
                        )
                        .item(
                            item("Rename\u{2026}", &home, move |home, window, cx| {
                                home.ask_rename_folder(rename.clone(), window, cx);
                            })
                            .icon(icon(Icon::Edit)),
                        )
                        .item(
                            item("Move to the top", &home, move |home, _, cx| {
                                home.move_folder(top.clone(), None, cx);
                            })
                            .icon(icon(Icon::ArrowLeft)),
                        )
                        .separator()
                        .item(
                            item("Remove the folder", &home, move |home, _, cx| {
                                home.delete_folder(gone.clone(), cx);
                            })
                            .icon(icon(Icon::Trash))
                            .danger(),
                        )
                    })
            })
            .collect();
        let none = rows.is_empty();
        div()
            .id("folders")
            .role(gpui_kit::Role::Tree)
            .aria_label("Folders")
            .flex()
            .flex_col()
            .gap(px(1.))
            .child(self.heading(
                "Folders",
                "new-folder",
                "New folder",
                |this, window, cx| this.ask_folder(None, window, cx),
                cx,
            ))
            .when(none && self.load == Load::Ready, |el| {
                el.child(self.hint("None yet. Drag projects into one to sort them.", cx))
            })
            .children(rows)
    }

    fn hint(&self, text: &'static str, cx: &App) -> Div {
        div().px_3().py_1().text_xs().text_color(cx.theme().muted_foreground).child(text)
    }

    fn render_tags(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let home = cx.weak_entity();
        let rows: Vec<_> = self
            .data
            .tags
            .iter()
            .map(|tag| {
                let here = self.page == Page::Projects && self.filter.tag.as_ref() == Some(&tag.id);
                let (id, home, tag) = (tag.id.clone(), home.clone(), tag.clone());
                self.row(key("tag", &id), here, cx)
                    .aria_label(format!("{}, {}", tag.name, tag.projects))
                    .pl_3()
                    .child(dot(tag_colour(&tag.color, cx), 8.).mx(px(3.)))
                    .child(div().flex_1().min_w_0().truncate().child(tag.name.clone()))
                    .child(
                        mono(grouped(tag.projects as usize))
                            .when(!here, |el| el.text_color(cx.theme().muted_foreground)),
                    )
                    .drag_over::<Dragged>(|s, _, _, cx| {
                        s.bg(Signal::of(cx).spark.opacity(0.14)).border_color(Signal::of(cx).spark)
                    })
                    .on_drop({
                        let id = id.clone();
                        cx.listener(move |this, dragged: &Dragged, _, cx| {
                            this.set_tag(dragged.0.clone(), id.clone(), true, cx);
                        })
                    })
                    .on_click({
                        let id = id.clone();
                        cx.listener(move |this, _, window, cx| {
                            this.narrow(
                                |f| *f = Filter { tag: Some(id.clone()), sort: f.sort, ..Default::default() },
                                window,
                                cx,
                            );
                        })
                    })
                    .context_menu(move |menu, window, cx| {
                        let (rename, gone): (Id, Id) = (id.clone(), id.clone());
                        let (tag, recolour) = (tag.clone(), home.clone());
                        menu.item(
                            item("Rename\u{2026}", &home, move |home, window, cx| {
                                home.ask_rename_tag(rename.clone(), window, cx);
                            })
                            .icon(icon(Icon::Edit)),
                        )
                        .submenu_with_icon(
                            Some(icon(Icon::ColourBy)),
                            "Colour",
                            window,
                            cx,
                            move |menu, _, _| {
                                (0..SERIES.len()).fold(menu, |menu, i| {
                                    let (tag, colour) = (tag.clone(), series_word(i));
                                    let now = tag.color == colour;
                                    menu.item(
                                        item(COLOURS[i], &recolour, move |home, _, cx| {
                                            home.retag(tag.clone(), tag.name.clone(), colour.clone(), cx);
                                        })
                                        .checked(now),
                                    )
                                })
                            },
                        )
                        .separator()
                        .item(
                            item("Remove the tag", &home, move |home, _, cx| {
                                home.delete_tag(gone.clone(), cx)
                            })
                            .icon(icon(Icon::Trash))
                            .danger(),
                        )
                    })
            })
            .collect();
        let none = rows.is_empty();
        div()
            .mt_4()
            .flex()
            .flex_col()
            .gap(px(1.))
            .child(self.heading(
                "Tags",
                "new-tag",
                "New tag",
                |this, window, cx| this.ask_tag(Vec::new(), window, cx),
                cx,
            ))
            .when(none && self.load == Load::Ready, |el| {
                el.child(self.hint("None yet. Tags mark what projects share.", cx))
            })
            .children(rows)
    }

    fn render_looks(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let mark = Mark::new("mark");
        let looks = [
            ("look-light", Icon::ThemeLight, "Light", Look::Light),
            ("look-dark", Icon::ThemeDark, "Dark", Look::Dark),
            ("look-system", Icon::ThemeSystem, "Match my system", Look::System),
        ];
        div()
            .flex_none()
            .p_3()
            .flex()
            .items_center()
            .gap_1()
            .border_t_1()
            .border_color(cx.theme().sidebar_border)
            .child(
                super::pieces::segments(&mark, cx)
                    .flex_1()
                    .id("looks")
                    .role(gpui_kit::Role::RadioGroup)
                    .aria_label("Theme")
                    .children(looks.map(|(id, glyph, label, look)| {
                        segment(id, label, self.look == look, &mark, cx)
                            .flex_1()
                            .child(icon(glyph).size(px(14.)))
                            .tooltip(tip(label))
                            .on_click(cx.listener(move |this, _, _, cx| this.set_look(look, cx)))
                    })),
            )
            // The shell answers these.
            .child(icon_button("rail-help", Icon::Help, "Help").on_click(|_, window, cx| {
                window.dispatch_action(Box::new(crate::keys::ShowShortcuts), cx);
            }))
            .child(icon_button("rail-settings", Icon::Settings, "Settings").on_click(|_, window, cx| {
                window.dispatch_action(Box::new(crate::keys::OpenSettings), cx);
            }))
    }
}
