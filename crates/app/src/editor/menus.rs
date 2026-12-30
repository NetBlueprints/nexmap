//! Right-click menus, and choosing a device to add at a point.

use gpui_kit::{
    component::menu::{PopupMenu, PopupMenuItem},
    *,
};
use nexmap_art::Icon;
use nexmap_model::{Arrow, Id, Link, ObjectContent, Point, Routing};

use super::{
    actions::*,
    canvas::{Canvas, Popup},
    library,
    picker::{Picker, PickerEvent},
    session::Session,
};
use crate::{assets::icon, overlay};

/// What the pointer was on, which decides the menu.
enum Target {
    Devices(usize),
    Link(Box<Link>),
    Object { note: bool, picture: bool },
    Nothing,
}

impl Canvas {
    pub(super) fn open_menu(&mut self, at: Point, window: &mut Window, cx: &mut Context<Self>) {
        self.finish_editing(true, cx);
        self.renew_scene(cx);
        let hit = self.object_under(at);
        if let Some(id) = &hit
            && !self.session.read(cx).selection().contains(id)
        {
            self.session.update(cx, |session, cx| session.select([id.clone()].into(), false, cx));
        }
        let session = self.session.read(cx);
        let document = session.document();
        let selection = session.selection();
        let target = match hit {
            None if selection.is_empty() || self.pointer_is_free(at) => Target::Nothing,
            _ => {
                let devices = session.selected_devices().count();
                let link = session.selected_links().next().filter(|_| selection.len() == 1);
                let object = selection.iter().find_map(|id| document.objects.get(id.as_str()));
                match (devices, link, object) {
                    (0, Some(link), _) => Target::Link(Box::new(link.clone())),
                    (0, None, Some(o)) => Target::Object {
                        note: matches!(o.content, ObjectContent::Text { .. }),
                        picture: matches!(o.content, ObjectContent::Image { .. }),
                    },
                    (n, ..) => Target::Devices(n),
                }
            }
        };
        let place = self.in_window(at);
        let menu = self.menu_for(target, at, window, cx);
        let gone = cx.subscribe_in(&menu, window, |this, _, _: &DismissEvent, window, cx| {
            this.popup = None;
            // The choice may have opened a field, which now has the keyboard.
            if this.editing.is_none() {
                this.focus.focus(window, cx);
            }
            cx.notify();
        });
        let key = overlay::closes_with_a_key(&menu, &self.focus, cx, |this| this.popup = None);
        menu.focus_handle(cx).focus(window, cx);
        self.popup = Some((place, Popup::Menu(menu), Subscription::join(gone, key)));
        cx.notify();
    }

    fn menu_for(
        &self,
        target: Target,
        at: Point,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<PopupMenu> {
        let session = self.session.read(cx);
        let count = session.selection().len();
        let locked = session.is_locked();
        let grouped = session.is_grouped();
        let layers: Vec<(Id, String)> =
            session.document().layers.iter().map(|l| (l.id.clone(), l.name.clone())).collect();
        let between = session.links_between_selected();
        let stands = crate::between::has_floors(session.document(), cx);
        let any_links = !session.document().links.is_empty();
        let (focus, this) = (self.focus.clone(), cx.entity());
        let entity = self.session.clone();

        PopupMenu::build(window, cx, move |menu, window, cx| {
            let menu = menu.action_context(focus).min_w(px(210.));
            let lock = if locked { ("Unlock", Icon::Unlock) } else { ("Lock", Icon::Lock) };
            let move_to = {
                let (layers, entity) = (layers.clone(), entity.clone());
                move |menu: PopupMenu, window: &mut Window, cx: &mut Context<PopupMenu>| {
                    if layers.len() < 2 {
                        return menu;
                    }
                    let (layers, entity) = (layers.clone(), entity.clone());
                    menu.submenu("Move to layer", window, cx, move |menu, _, _| {
                        layers.iter().fold(menu, |menu, (id, name)| {
                            let (id, entity) = (id.clone(), entity.clone());
                            menu.item(PopupMenuItem::new(name.clone()).on_click(move |_, _, cx| {
                                entity.update(cx, |s, cx| s.move_to_layer(&id, cx));
                            }))
                        })
                    })
                }
            };
            let edit = |menu: PopupMenu| {
                menu.menu_with_icon("Cut", icon(Icon::Cut), Box::new(Cut))
                    .menu_with_icon("Copy", icon(Icon::Copy), Box::new(Copy))
                    .menu_with_icon("Duplicate", icon(Icon::Duplicate), Box::new(Duplicate))
            };
            let stack = |menu: PopupMenu| {
                menu.menu_with_icon("Bring to front", icon(Icon::BringForward), Box::new(BringToFront))
                    .menu_with_icon("Send to back", icon(Icon::SendBackward), Box::new(SendToBack))
                    .menu_with_icon(lock.0, icon(lock.1), Box::new(ToggleLock))
            };
            let remove = |menu: PopupMenu| {
                menu.separator().item(
                    PopupMenuItem::new("Delete").icon(icon(Icon::Trash)).action(Box::new(Delete)).danger(),
                )
            };
            match target {
                Target::Devices(devices) => {
                    let mut menu = menu;
                    if count == 1 {
                        menu = menu
                            .menu_with_icon("Rename", icon(Icon::Edit), Box::new(Rename))
                            .menu_with_icon("Add a backup beside it", icon(Icon::Copy), Box::new(AddTwin))
                            .menu_with_icon("Add a task", icon(Icon::Tasks), Box::new(AddTask));
                        if stands {
                            let words = crate::between::show_words();
                            menu = menu.menu_with_icon(
                                words,
                                icon(Icon::Location),
                                Box::new(crate::keys::ShowOnFloor),
                            );
                        }
                        menu = menu.separator();
                    }
                    if count > 1 {
                        menu = menu.submenu_with_icon(
                            Some(icon(Icon::AlignLeft)),
                            "Align",
                            window,
                            cx,
                            |menu, _, _| {
                                menu.menu_with_icon("Left", icon(Icon::AlignLeft), Box::new(AlignLeft))
                                    .menu_with_icon("Centre", icon(Icon::AlignCentre), Box::new(AlignCentre))
                                    .menu_with_icon("Right", icon(Icon::AlignRight), Box::new(AlignRight))
                                    .separator()
                                    .menu_with_icon("Top", icon(Icon::AlignTop), Box::new(AlignTop))
                                    .menu_with_icon("Middle", icon(Icon::AlignMiddle), Box::new(AlignMiddle))
                                    .menu_with_icon("Bottom", icon(Icon::AlignBottom), Box::new(AlignBottom))
                            },
                        );
                        if count > 2 {
                            menu = menu
                                .menu_with_icon(
                                    "Space evenly across",
                                    icon(Icon::DistributeHorizontal),
                                    Box::new(DistributeAcross),
                                )
                                .menu_with_icon(
                                    "Space evenly down",
                                    icon(Icon::DistributeVertical),
                                    Box::new(DistributeDown),
                                );
                        }
                        menu = menu.menu_with_icon("Tidy up", icon(Icon::Tidy), Box::new(TidyUp)).separator();
                        if !between.is_empty() {
                            menu = routes(menu, "Links between them", between.clone(), &entity, window, cx)
                                .separator();
                        }
                        if devices > 1 {
                            menu = menu
                                .menu_with_icon(
                                    "Join into one network",
                                    icon(Icon::Topology),
                                    Box::new(JoinTogether),
                                )
                                .menu_with_icon("Join to the hub", icon(Icon::Connect), Box::new(JoinToHub))
                                .menu_with_icon(
                                    "Segment into a subnet",
                                    icon(Icon::Address),
                                    Box::new(SegmentSelection),
                                )
                                .separator();
                        }
                        menu = menu.menu_with_icon("Group", icon(Icon::Group), Box::new(Group));
                    }
                    if grouped {
                        menu = menu.menu_with_icon("Ungroup", icon(Icon::Ungroup), Box::new(Ungroup));
                    }
                    if count > 1 || grouped {
                        menu = menu.separator();
                    }
                    let _ = devices;
                    menu = stack(edit(menu).separator());
                    menu = move_to(menu, window, cx);
                    if devices == 2 {
                        menu = menu.separator().menu_with_icon(
                            "Check the path between them",
                            icon(Icon::PathCheck),
                            Box::new(CheckPath),
                        );
                    }
                    remove(menu)
                }
                Target::Link(link) => {
                    let id = link.id.clone();
                    let split = link.split_vlans == Some(true);
                    let arrow = link.arrow.clone().unwrap_or(Arrow::End);
                    let mut menu =
                        menu.menu_with_icon("Rename", icon(Icon::Edit), Box::new(Rename)).separator();
                    menu = route_items(menu, link.routing.as_ref(), vec![id.clone()], &entity);
                    menu =
                        menu.menu_with_icon("Route round devices", icon(Icon::Link), Box::new(RouteAround));
                    menu = menu.separator();
                    for (label, value) in
                        [("No arrow", Arrow::None), ("Arrow", Arrow::End), ("Arrows both ways", Arrow::Both)]
                    {
                        let (id, entity, checked) = (id.clone(), entity.clone(), arrow == value);
                        menu = menu.item(PopupMenuItem::new(label).checked(checked).on_click(
                            move |_, _, cx| {
                                entity.update(cx, |s, cx| {
                                    s.edit("Arrow", cx, |d| {
                                        d.links.update(id.as_str(), |l| l.arrow = Some(value.clone()));
                                    })
                                });
                            },
                        ));
                    }
                    let (one, all) = (entity.clone(), entity.clone());
                    let (look, id) = (link.clone(), id.clone());
                    menu = menu
                        .separator()
                        .item(PopupMenuItem::new("One line for each VLAN").checked(split).on_click(
                            move |_, _, cx| {
                                one.update(cx, |s, cx| {
                                    s.edit("VLAN lines", cx, |d| {
                                        d.links.update(id.as_str(), |l| l.split_vlans = Some(!split));
                                    })
                                });
                            },
                        ))
                        .item(PopupMenuItem::new("Give every link this look").on_click(move |_, _, cx| {
                            let look = look.clone();
                            all.update(cx, |s, cx| {
                                let ids: Vec<Id> = s.document().links.ids().cloned().collect();
                                s.edit("Link look", cx, |d| {
                                    for id in &ids {
                                        d.links.update(id.as_str(), |l| {
                                            l.routing = look.routing.clone();
                                            l.style = look.style.clone();
                                            l.width = look.width;
                                            l.arrow = look.arrow.clone();
                                            l.color = look.color.clone();
                                        });
                                    }
                                })
                            });
                        }));
                    remove(menu)
                }
                Target::Object { note, picture } => {
                    let mut menu = menu;
                    if !picture {
                        let label = if note { "Edit text" } else { "Rename" };
                        menu = menu.menu_with_icon(label, icon(Icon::Edit), Box::new(Rename)).separator();
                    }
                    menu = stack(edit(menu).separator());
                    remove(move_to(menu, window, cx))
                }
                Target::Nothing => {
                    let add = this.clone();
                    let mut menu = menu
                        .item(PopupMenuItem::new("Add a device here").icon(icon(Icon::Plus)).on_click(
                            move |_, window, cx| add.update(cx, |this, cx| this.open_add(at, window, cx)),
                        ))
                        .menu_with_icon("Add a note", icon(Icon::Note), Box::new(NoteTool))
                        .menu_with_icon("Draw a zone", icon(Icon::Zone), Box::new(ZoneTool))
                        .separator()
                        .menu_with_icon("Paste", icon(Icon::Paste), Box::new(Paste))
                        .menu_with_icon("Select everything", icon(Icon::Select), Box::new(SelectAll))
                        .separator()
                        .menu_with_icon("Fit to window", icon(Icon::Fit), Box::new(Fit))
                        .menu_with_icon("Tidy up", icon(Icon::Tidy), Box::new(TidyUp))
                        .menu_with_icon("Arrange in rows", icon(Icon::Topology), Box::new(ArrangeInRows))
                        .menu_with_icon("Tidy by site", icon(Icon::Tidy), Box::new(TidyBySite));
                    if any_links {
                        menu = routes(menu, "Every link", Vec::new(), &entity, window, cx).menu_with_icon(
                            "Route links round devices",
                            icon(Icon::Link),
                            Box::new(RouteAround),
                        );
                    }
                    menu
                }
            }
        })
    }

    /// Opens the list of device types, to add one at a point in the canvas.
    /// Asks what to add in the middle of the view, where there is room.
    pub(super) fn open_add_beside(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (width, height) = self.window_size();
        self.open_add(Point { x: width / 2., y: height / 2. }, window, cx);
        if let Some((_, Popup::Add(_, place), _)) = &mut self.popup {
            *place = None;
        }
    }

    /// Asks what to add right here.
    pub(super) fn open_add(&mut self, at: Point, window: &mut Window, cx: &mut Context<Self>) {
        self.finish_editing(true, cx);
        let place = self.plane.unproject(self.viewport.to_scene(at));
        let picker = cx.new(|cx| {
            Picker::new(library::choices(), "Add a device", "No device is called that.", window, cx)
        });
        picker.update(cx, |picker, cx| picker.focus(window, cx));
        let picked = cx.subscribe_in(&picker, window, |this, _, event, window, cx| {
            if let PickerEvent::Picked(key) = event
                && let Some((_, Popup::Add(_, place), _)) = &this.popup
            {
                let place = *place;
                let kind = library::Kind::from_key(key);
                kind.remember(cx);
                this.add_device(kind, place, cx);
            }
            this.popup = None;
            this.focus.focus(window, cx);
            cx.notify();
        });
        self.popup = Some((self.in_window(at), Popup::Add(picker, Some(place)), picked));
        cx.notify();
    }

    pub(super) fn open_popup(&self, _: &mut Context<Self>) -> Option<AnyElement> {
        let (at, popup, _) = self.popup.as_ref()?;
        let inner = match popup {
            Popup::Menu(menu) => menu.clone().into_any_element(),
            Popup::Add(picker, _) => picker.clone().into_any_element(),
        };
        let floating = anchored().position(*at).snap_to_window_with_margin(px(8.));
        Some(
            deferred(floating.child(div().debug_selector(|| "canvas-menu".into()).occlude().child(inner)))
                .with_priority(1)
                .into_any_element(),
        )
    }
}

fn routes(
    menu: PopupMenu,
    label: &'static str,
    links: Vec<Id>,
    session: &Entity<Session>,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    let session = session.clone();
    menu.submenu(label, window, cx, move |menu, _, _| route_items(menu, None, links.clone(), &session))
}

fn route_items(
    mut menu: PopupMenu,
    now: Option<&Routing>,
    links: Vec<Id>,
    session: &Entity<Session>,
) -> PopupMenu {
    for (label, routing) in
        [("Straight", Routing::Straight), ("Right-angled", Routing::Orthogonal), ("Curved", Routing::Curved)]
    {
        let checked = !links.is_empty() && now.unwrap_or(&Routing::Straight) == &routing && links.len() == 1;
        let (links, session) = (links.clone(), session.clone());
        menu = menu.item(PopupMenuItem::new(label).checked(checked).on_click(move |_, _, cx| {
            session.update(cx, |s, cx| s.route_links(&links, routing.clone(), cx));
        }));
    }
    menu
}
