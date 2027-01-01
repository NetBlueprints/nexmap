//! The subnet calculator: look at a range, cut it up, or fit networks into it.

use gpui_kit::{
    component::{
        ActiveTheme as _, Disableable as _, Selectable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        input::{Input, InputEvent, InputState, Textarea, TextareaState},
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Icon;
use nexmap_engine::ip::Cidr;
use nexmap_plan::subnets::{self, VlsmRequest};

use super::{Panel, bar};
use crate::{
    assets::icon,
    editor::fields::{Pick, chooser},
    theme::{MONO, Signal},
    ui::{eyebrow, tab_leaves},
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tool {
    Calculate,
    Split,
    Plan,
}

pub struct State {
    pub open: bool,
    tool: Tool,
    range: Entity<InputState>,
    needs: Entity<TextareaState>,
    /// The size of each part of a split.
    prefix: Option<u8>,
    _typing: [Subscription; 2],
}

impl State {
    pub fn new(window: &mut Window, cx: &mut Context<Panel>) -> Self {
        let range = cx
            .new(|cx| InputState::new(window, cx).placeholder("192.168.0.0/22").default_value("10.0.0.0/22"));
        let needs = cx.new(|cx| {
            TextareaState::new(window, cx).default_value("Staff 120\nVoice 60\nGuests 200\nCameras 24")
        });
        let typing = [
            cx.subscribe(&range, |_: &mut Panel, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            }),
            cx.subscribe(&needs, |_: &mut Panel, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            }),
        ];
        Self { open: false, tool: Tool::Plan, range, needs, prefix: None, _typing: typing }
    }
}

/// Lines such as "Staff 120": a name, then how many devices.
fn requests(text: &str) -> Vec<VlsmRequest> {
    text.lines()
        .take(500)
        .filter_map(|line| {
            let (name, hosts) = line.trim().rsplit_once([' ', '\t', ','])?;
            let hosts = hosts.trim().parse().ok().filter(|n| *n > 0)?;
            let name = name.trim().trim_end_matches(',').to_owned();
            Some(VlsmRequest { name, hosts })
        })
        .collect()
}

impl Panel {
    fn add_ranges(&mut self, ranges: &[(String, Cidr)], cx: &mut Context<Self>) {
        let mut added = 0;
        self.edit("Add subnets", cx, |document| added = subnets::add_subnets(document, ranges).len());
        let text = match added {
            0 => "The IP plan has these already.".to_owned(),
            1 => "One subnet was added to the IP plan.".to_owned(),
            n => format!("{n} subnets were added to the IP plan."),
        };
        self.session.update(cx, |session, cx| match added {
            0 => session.remark(text, cx),
            _ => session.notice(text, cx),
        });
    }

    pub(super) fn calculator(&mut self, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let (muted, border) = (theme.muted_foreground, theme.border);
        let bad = Signal::of(cx).bad;
        let range = self.calculator.range.read(cx).value();
        let tool = self.calculator.tool;
        let tabs = [("Calculate", Tool::Calculate), ("Split", Tool::Split), ("Plan", Tool::Plan)].map(
            |(label, which)| {
                Button::new(label).outline().small().label(label).selected(tool == which).on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.calculator.tool = which;
                        cx.notify();
                    }),
                )
            },
        );
        let header = bar(cx)
            .child(Button::new("back").ghost().small().icon(icon(Icon::ArrowLeft)).label("IP plan").on_click(
                cx.listener(|this, _, _, cx| {
                    this.calculator.open = false;
                    cx.notify();
                }),
            ))
            .children(tabs);
        let fact = |name: &'static str, value: String| {
            div()
                .flex()
                .flex_col()
                .gap_0p5()
                .w(px(170.))
                .child(eyebrow(name, cx))
                .child(div().font_family(MONO).text_sm().child(value))
        };
        let wrong = |text: String| div().text_sm().text_color(bad).child(text).into_any_element();
        let line = |name: String, cidr: &Cidr, detail: String| {
            div()
                .flex()
                .items_center()
                .gap_3()
                .h(px(26.))
                .border_b_1()
                .border_color(border.opacity(0.6))
                .child(div().w(px(150.)).truncate().text_sm().child(name))
                .child(div().w(px(170.)).font_family(MONO).text_xs().child(cidr.to_string()))
                .child(div().text_xs().text_color(muted).child(detail))
        };
        let taken: Vec<String> =
            self.session.read(cx).document().subnets.iter().map(|s| s.cidr.clone()).collect();

        let (extra, result, add): (Option<AnyElement>, AnyElement, Vec<(String, Cidr)>) = match tool {
            Tool::Calculate => match subnets::calculate(&range) {
                Err(e) => (None, wrong(e.to_string()), Vec::new()),
                Ok(info) => {
                    let or = |v: Option<std::net::IpAddr>| v.map_or("None".into(), |ip| ip.to_string());
                    let facts = div()
                        .flex()
                        .flex_wrap()
                        .gap_x_6()
                        .gap_y_4()
                        .child(fact("Network", info.cidr.to_string()))
                        .child(fact("First address", info.first_host.to_string()))
                        .child(fact("Last address", info.last_host.to_string()))
                        .child(fact("Room for", format!("{} devices", info.usable_hosts)))
                        .child(fact("Mask", or(info.netmask)))
                        .child(fact("Wildcard", or(info.wildcard)))
                        .child(fact("Broadcast", or(info.broadcast)));
                    (None, facts.into_any_element(), vec![(String::new(), info.cidr)])
                }
            },
            Tool::Split => {
                let whole = Cidr::parse(&range);
                let prefix = self
                    .calculator
                    .prefix
                    .filter(|p| whole.is_some_and(|c| *p > c.prefix()))
                    .or_else(|| whole.map(|c| (c.prefix() + 2).min(if c.is_ipv4() { 32 } else { 128 })));
                let picks: Vec<Pick> = whole
                    .map(|c| {
                        let most = if c.is_ipv4() { 32 } else { 128 };
                        (c.prefix() + 1..=most.min(c.prefix() + 10))
                            .map(|p| {
                                Pick::new(
                                    p.to_string(),
                                    format!("{} parts of /{p}", 1u32 << (p - c.prefix())),
                                )
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                let this = cx.weak_entity();
                let choose = div().flex().flex_col().gap_1().child(eyebrow("Cut into", cx)).child(chooser(
                    "parts",
                    "Cut into",
                    Some(prefix.map(|p| p.to_string()).unwrap_or_default().into()),
                    picks,
                    move |key, _, cx| {
                        let prefix = key.parse().ok();
                        let _ = this.update(cx, |this, cx| {
                            this.calculator.prefix = prefix;
                            cx.notify();
                        });
                    },
                ));
                match prefix.ok_or(subnets::SubnetError::NeedsIpv4).and_then(|p| subnets::split(&range, p)) {
                    Err(_) if whole.is_none() => (
                        Some(choose.into_any_element()),
                        wrong("This is not an address range. Write it like 10.0.0.0/24.".into()),
                        Vec::new(),
                    ),
                    Err(e) => (Some(choose.into_any_element()), wrong(e.to_string()), Vec::new()),
                    Ok(parts) => {
                        let rows = parts.iter().take(128).enumerate().map(|(i, c)| {
                            let hosts = c.hosts();
                            line(format!("Part {}", i + 1), c, format!("{} to {}", hosts.first, hosts.last))
                        });
                        let list = div().flex().flex_col().children(rows).into_any_element();
                        let add = parts.iter().map(|c| (String::new(), *c)).collect();
                        (Some(choose.into_any_element()), list, add)
                    }
                }
            }
            Tool::Plan => {
                let needs = requests(&self.calculator.needs.read(cx).value());
                let form = div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(eyebrow("Networks and how many devices", cx))
                    .child(tab_leaves(
                        Textarea::new(&self.calculator.needs)
                            .h(px(96.))
                            .font_family(MONO)
                            .text_xs()
                            .aria_label("Networks and how many devices each holds"),
                    ))
                    .into_any_element();
                match subnets::plan_vlsm(&range, &needs, taken.iter()) {
                    Err(e) => (Some(form), wrong(e.to_string()), Vec::new()),
                    Ok(plan) => {
                        let rows = plan.allocations.iter().map(|a| {
                            line(
                                a.name.clone(),
                                &a.cidr,
                                format!("{} devices, room for {} more", a.hosts, a.spare),
                            )
                        });
                        let free: Vec<String> = plan.free.iter().take(12).map(|c| c.to_string()).collect();
                        let list = div()
                            .flex()
                            .flex_col()
                            .children(rows)
                            .children(plan.unplaced.iter().map(|r| {
                                div().h(px(26.)).flex().items_center().text_sm().text_color(bad).child(
                                    format!("{} does not fit. It needs {} addresses.", r.name, r.hosts),
                                )
                            }))
                            .when(!free.is_empty(), |el| {
                                el.child(
                                    div()
                                        .pt_3()
                                        .text_xs()
                                        .text_color(muted)
                                        .child(format!("Left over: {}", free.join(", "))),
                                )
                            });
                        let add = plan.allocations.iter().map(|a| (a.name.clone(), a.cidr)).collect();
                        (Some(form), list.into_any_element(), add)
                    }
                }
            }
        };
        let none = add.is_empty();
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                header.child(div().flex_1()).child(
                    Button::new("add-ranges")
                        .primary()
                        .small()
                        .label("Add to the IP plan")
                        .disabled(none)
                        .on_click(cx.listener(move |this, _, _, cx| this.add_ranges(&add, cx))),
                ),
            )
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(
                        div()
                            .id("calculator-form")
                            .flex()
                            .flex_col()
                            .flex_none()
                            .gap_3()
                            .w(px(290.))
                            .h_full()
                            .overflow_y_scroll()
                            .p_4()
                            .border_r_1()
                            .border_color(border)
                            .child(
                                div().flex().flex_col().gap_1().child(eyebrow("Range", cx)).child(
                                    Input::new(&self.calculator.range)
                                        .small()
                                        .font_family(MONO)
                                        .aria_label("Range"),
                                ),
                            )
                            .children(extra),
                    )
                    .child(
                        div()
                            .id("calculator-result")
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .overflow_y_scroll()
                            .p_4()
                            .child(result),
                    ),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::requests;

    #[test]
    fn needs_are_read_a_line_each() {
        let read = requests("Staff 120\n\nGuest Wi-Fi, 60\nnonsense\nVoice zero\nEmpty 0");
        let read: Vec<(&str, u64)> = read.iter().map(|r| (r.name.as_str(), r.hosts)).collect();
        assert_eq!(read, [("Staff", 120), ("Guest Wi-Fi", 60)]);
    }
}
