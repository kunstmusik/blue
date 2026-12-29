use super::*;
use crate::style::BlueButton;
use crate::style::{BlueTypography, TextRole};
use blue_host::libraries::NodeKind;
use gpui_kit::{
    assets::IconName,
    base::Disableable,
    component::{
        Icon, Sizable, Size,
        button::{Button, ButtonVariants},
        input::{Input, Textarea},
    },
    prelude::FluentBuilder as _,
};

const REGISTER: &str = "https://blue.kunstmusik.com/register";
const RECOVER: &str = "https://blue.kunstmusik.com/forgot-password";
const TERMS: &str = "https://blue.kunstmusik.com/terms#licensing";
const ACCEPT_TERMS: &str = "https://blue.kunstmusik.com/accept-terms";

impl Render for ShareDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let viewport = window.viewport_size();
        let width = (viewport.width * 0.9).min(unit(1152.).to_pixels(window.rem_size()));
        let constrained = width < unit(800.).to_pixels(window.rem_size());
        let body = if !self.ready {
            match &self.open_error {
                Some(problem) => center(retry(
                    problem,
                    "share-retry-open",
                    self.busy(Lane::Open),
                    cx.listener(|this, _, _, cx| this.connect(cx)),
                )),
                None => center(muted("Opening Blue Share…")),
            }
        } else {
            match self.tab {
                Tab::Import => self.import_view(constrained, cx),
                Tab::Export if self.signed_in() => self.export_view(constrained, cx),
                Tab::Export => self.sign_in_required(cx),
                Tab::Manage if self.signed_in() => self.manage_view(constrained, cx),
                Tab::Manage if matches!(self.write, Some(Write::SignOut)) => {
                    center(waiting("Signing Out…"))
                }
                Tab::Manage => self.sign_in_view(cx),
            }
        };

        div()
            .debug_selector(|| "blue-share-dialog".into())
            .h(crate::window_frame::dialog_height(
                viewport.height * 0.85,
                px(2.),
                window,
            ))
            .w_full()
            .flex()
            .flex_col()
            .blue_text(TextRole::Body)
            .text_color(rgb(palette::FOREGROUND))
            .child(self.header(constrained, cx))
            .when_some(
                self.account_notice
                    .as_ref()
                    .filter(|_| !self.ready || self.tab != Tab::Manage || self.signed_in()),
                |root, notice| {
                    root.child(
                        div()
                            .px(unit(16.))
                            .py(unit(8.))
                            .border_b_1()
                            .border_color(rgb(palette::SURFACE_EDGE))
                            .child(notice.clone()),
                    )
                },
            )
            .child(body)
    }
}

impl ShareDialog {
    fn header(&self, constrained: bool, cx: &Context<Self>) -> Div {
        let disabled = !self.ready || self.write.is_some() || self.review.is_some();
        let groups = segmented().children(
            [
                ("share-instruments", "Instruments", ShareKind::Instrument),
                ("share-effects", "Effects", ShareKind::Effect),
                ("share-sounds", "SoundObjects", ShareKind::SoundObject),
            ]
            .into_iter()
            .map(|(id, label, group)| {
                segment(id, label, self.kind == group)
                    .disabled(disabled)
                    .on_click(
                        cx.listener(move |this, _, window, cx| this.select_kind(group, window, cx)),
                    )
            }),
        );
        let tabs = segmented().children(
            [
                ("share-import", "Import", Tab::Import),
                ("share-export", "Export", Tab::Export),
                ("share-manage", "Manage", Tab::Manage),
            ]
            .into_iter()
            .map(|(id, label, tab)| {
                segment(id, label, self.tab == tab)
                    .disabled(disabled)
                    .on_click(cx.listener(move |this, _, _, cx| this.select_tab(tab, cx)))
            }),
        );
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(unit(6.))
            .px(unit(16.))
            .py(unit(12.))
            .border_b_1()
            .border_color(rgb(palette::SURFACE_EDGE))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(unit(if constrained { 8. } else { 24. }))
                    .child(
                        crate::style::dialog_heading("Blue Share")
                            .text_color(rgb(palette::EMPHASIS)),
                    )
                    .child(groups)
                    .child(tabs),
            )
            .child(
                Button::new("share-close")
                    .with_size(Size::Small)
                    .ghost()
                    .icon(Icon::new(IconName::X).size(unit(20.)))
                    .accessibility_label("Close Blue Share")
                    .disabled(!self.can_dismiss())
                    .on_click(cx.listener(|this, _, window, cx| this.dismiss(window, cx))),
            )
    }

    fn import_view(&self, constrained: bool, cx: &Context<Self>) -> Div {
        let count = self.public.items.len();
        let heading = self
            .category
            .and_then(|id| self.categories.iter().find(|cat| cat.id == id))
            .map_or_else(
                || "LATEST SUBMISSIONS".into(),
                |cat| cat.name.to_uppercase(),
            );
        columns()
            .child(
                column()
                    .w(if constrained {
                        relative(0.26)
                    } else {
                        unit(256.).into()
                    })
                    .border_r_1()
                    .border_color(rgb(palette::SURFACE_EDGE))
                    .child(section_bar("BROWSE"))
                    .child(
                        scroll("share-categories")
                            .p(unit(8.))
                            .child(
                                row_button("share-latest", self.category.is_none())
                                    .accessibility_label("Latest Submissions")
                                    .child(
                                        div()
                                            .w_full()
                                            .flex()
                                            .items_center()
                                            .gap(unit(8.))
                                            .child(
                                                Icon::new(IconName::Sparkles)
                                                    .size(unit(16.))
                                                    .text_color(rgb(palette::PRIMARY)),
                                            )
                                            .child(if constrained {
                                                "Latest"
                                            } else {
                                                "Latest Submissions"
                                            }),
                                    )
                                    .disabled(self.write.is_some())
                                    .on_click(
                                        cx.listener(|this, _, _, cx| this.pick_category(None, cx)),
                                    ),
                            )
                            .child(
                                div()
                                    .mt(unit(12.))
                                    .pt(unit(8.))
                                    .border_t_1()
                                    .border_color(rgba(palette::FAINT_DIVIDER))
                                    .child(caption("CATEGORIES").px(unit(10.)).py(unit(4.)))
                                    .child(self.category_tree(false, cx)),
                            ),
                    ),
            )
            .child(
                column()
                    .flex_1()
                    .border_r_1()
                    .border_color(rgb(palette::SURFACE_EDGE))
                    .child(
                        section_bar(heading)
                            .justify_between()
                            .gap(unit(5.))
                            .child(muted(format!(
                                "{count} {}",
                                if count == 1 { "item" } else { "items" }
                            ))),
                    )
                    .child(self.table(false, cx)),
            )
            .child(
                column()
                    .w(if constrained {
                        relative(0.33)
                    } else {
                        unit(320.).into()
                    })
                    .p(unit(16.))
                    .child(
                        caption("RESOURCE DETAILS")
                            .pb(unit(8.))
                            .border_b_1()
                            .border_color(rgba(palette::DIVIDER)),
                    )
                    .child(
                        scroll("share-detail")
                            .py(unit(12.))
                            .child(self.public_detail(cx)),
                    )
                    .child(
                        div()
                            .pt(unit(12.))
                            .border_t_1()
                            .border_color(rgba(palette::DIVIDER))
                            .child(
                                primary(
                                    "share-import-into-library",
                                    if matches!(self.write, Some(Write::Import)) {
                                        "Importing…"
                                    } else {
                                        "Import to Library"
                                    },
                                )
                                .icon(Icon::new(IconName::Download).size(unit(15.)))
                                .w_full()
                                .disabled(self.detail.is_none() || self.write.is_some())
                                .on_click(cx.listener(|this, _, _, cx| this.import(cx))),
                            ),
                    ),
            )
    }

    fn category_tree(&self, destination: bool, cx: &Context<Self>) -> Div {
        let mut list = div().flex().flex_col().gap(unit(1.));
        if self.busy(Lane::Categories) && self.categories.is_empty() {
            return list.child(muted("Loading categories…").p(unit(10.)));
        }
        if let Some(problem) = &self.category_error {
            list = list.child(
                retry(
                    problem,
                    "share-retry-categories",
                    self.busy(Lane::Categories),
                    cx.listener(|this, _, _, cx| this.categories(cx)),
                )
                .p(unit(10.)),
            );
        }
        if self.categories.is_empty() {
            return list.child(muted("No items").p(unit(12.)));
        }
        let selected = if destination {
            self.export.destination
        } else {
            self.category
        };
        let mut by_parent: HashMap<Option<u32>, Vec<&ShareCategory>> = HashMap::new();
        for category in &self.categories {
            by_parent
                .entry(category.parent_id)
                .or_default()
                .push(category);
        }
        for group in by_parent.values_mut() {
            group.sort_by_key(|category| category.id);
        }
        let mut stack = Vec::new();
        if let Some(roots) = by_parent.get(&None) {
            stack.extend(roots.iter().rev().map(|root| (0, *root)));
        }
        while let Some((depth, node)) = stack.pop() {
            let id = node.id;
            let open = self.expanded.contains(&id);
            if open && let Some(children) = by_parent.get(&Some(id)) {
                stack.extend(children.iter().rev().map(|node| (depth + 1, *node)));
            }
            list = list.child(
                div()
                    .flex()
                    .items_center()
                    .pl(unit(12. * depth.min(12) as f32))
                    .child(if by_parent.contains_key(&Some(id)) {
                        Button::new(SharedString::from(format!("share-category-toggle-{id}")))
                            .ghost()
                            .with_size(Size::Small)
                            .icon(
                                Icon::new(if open {
                                    IconName::ChevronDown
                                } else {
                                    IconName::ChevronRight
                                })
                                .size(unit(13.)),
                            )
                            .accessibility_label(format!(
                                "{} {}",
                                if open { "Collapse" } else { "Expand" },
                                node.name
                            ))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if !this.expanded.remove(&id) {
                                    this.expanded.insert(id);
                                }
                                cx.notify();
                            }))
                            .into_any_element()
                    } else {
                        div().w(unit(22.)).into_any_element()
                    })
                    .child(
                        row_button(
                            SharedString::from(format!("share-category-{id}")),
                            selected == Some(id),
                        )
                        .blue_label(node.name.clone())
                        .disabled(self.write.is_some())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if destination {
                                this.select_destination(id, cx);
                            } else {
                                this.pick_category(Some(id), cx);
                            }
                        })),
                    ),
            );
        }
        list
    }

    fn table(&self, owned: bool, cx: &Context<Self>) -> Stateful<Div> {
        let (listing, selected, lane) = if owned {
            (&self.mine, self.owned, Lane::Mine)
        } else {
            (&self.public, self.selected, Lane::Public)
        };
        let busy = self.busy(lane);
        let mut list = div().flex().flex_col();
        if let Some(problem) = &listing.problem {
            list = list.child(
                retry(
                    problem,
                    "share-retry-listing",
                    busy,
                    cx.listener(move |this, _, _, cx| {
                        if owned {
                            this.load_mine(false, cx);
                        } else {
                            this.load_public(false, cx);
                        }
                    }),
                )
                .h(unit(128.))
                .p(unit(12.))
                .text_center()
                .items_center()
                .justify_center(),
            );
        } else if listing.items.is_empty() {
            list = list.child(waiting(if busy {
                "Loading resources…"
            } else if owned {
                "You have no submissions in this group."
            } else {
                "No resources found."
            }));
        }
        if !listing.items.is_empty() {
            list = list.child(
                table_cells("Name", if owned { "Category" } else { "Author" }, "Date")
                    .bg(rgb(palette::SURFACE))
                    .text_color(rgb(palette::MUTED))
                    .blue_text(TextRole::Callout),
            );
        }
        list = list.children(listing.items.iter().map(|resource| {
            let key = resource.key();
            Button::new(SharedString::from(format!("share-resource-{}", key.id)))
                .ghost()
                .w_full()
                .h_auto()
                .px_0()
                .items_start()
                .rounded_none()
                .when(selected == Some(key), |button| {
                    button.bg(rgb(palette::SELECTED_TAB))
                })
                .accessibility_label(format!("Select {}", resource.name))
                .disabled(self.write.is_some())
                .child(table_cells(
                    resource.name.clone(),
                    if owned {
                        resource.category.name.clone()
                    } else {
                        resource.author.name.clone()
                    },
                    date(resource).to_owned(),
                ))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if owned {
                        this.owned = Some(key);
                        cx.notify();
                    } else {
                        this.load_detail(key, cx);
                    }
                }))
        }));
        scroll(if owned {
            "share-owned-list"
        } else {
            "share-public-list"
        })
        .child(list)
        .when(listing.cursor.is_some(), |scroll| {
            scroll.child(
                div().flex().justify_center().p(unit(12.)).child(
                    secondary(
                        "share-more-resources",
                        if busy { "Loading…" } else { "Load More" },
                    )
                    .disabled(busy || self.write.is_some())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if owned {
                            this.load_mine(true, cx)
                        } else {
                            this.load_public(true, cx)
                        }
                    })),
                ),
            )
        })
    }

    fn public_detail(&self, cx: &Context<Self>) -> Div {
        if self.busy(Lane::Detail) {
            return waiting("Loading details…");
        }
        if let Some(problem) = &self.detail_error
            && let Some(key) = self.selected
        {
            return retry(
                problem,
                "share-retry-detail",
                false,
                cx.listener(move |this, _, _, cx| this.load_detail(key, cx)),
            );
        }
        self.detail.as_ref().map_or_else(
            || waiting("Select a resource to view its details."),
            |resource| {
                resource_details(resource, true)
                    .when_some(self.import_feedback.as_ref(), |view, (success, message)| {
                        view.child(feedback(*success, message))
                    })
            },
        )
    }

    fn sign_in_required(&self, cx: &Context<Self>) -> Div {
        center(
            card(440.)
                .items_center()
                .text_center()
                .child(heading("Sign in required"))
                .child(muted("Sign in to publish library resources to Blue Share."))
                .child(
                    primary("share-go-sign-in", "Go to Sign In")
                        .on_click(cx.listener(|this, _, _, cx| this.select_tab(Tab::Manage, cx))),
                ),
        )
    }

    fn sign_in_view(&self, cx: &Context<Self>) -> Div {
        let disabled = self.write.is_some();
        center(
            card(384.)
                .child(heading("Sign in to Blue Share").text_center())
                .child(muted("Sign in to export and manage your submissions.").text_center())
                .when_some(self.account_notice.as_ref(), |card, message| {
                    card.child(feedback(false, message))
                })
                .child(
                    div().flex().flex_col().gap(unit(4.)).child("Email").child(
                        Input::new(&self.email)
                            .aria_label("Email")
                            .disabled(disabled)
                            .blue_text(TextRole::Body),
                    ),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(unit(4.))
                        .child("Password")
                        .child(
                            Input::new(&self.password)
                                .aria_label("Password")
                                .disabled(disabled)
                                .blue_text(TextRole::Body),
                        ),
                )
                .child(
                    primary(
                        "share-sign-in",
                        if disabled { "Signing In…" } else { "Sign In" },
                    )
                    .disabled(!self.can_sign_in(cx))
                    .on_click(cx.listener(|this, _, window, cx| this.sign_in(window, cx))),
                )
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .flex_wrap()
                        .border_t_1()
                        .border_color(rgb(palette::SURFACE_EDGE))
                        .pt(unit(8.))
                        .child(link("share-register", "Create Account", REGISTER))
                        .child(link("share-recover", "Forgot Password?", RECOVER)),
                ),
        )
    }

    fn manage_view(&self, constrained: bool, cx: &Context<Self>) -> Div {
        let item = self
            .mine
            .items
            .iter()
            .find(|resource| Some(resource.key()) == self.owned);
        let identity = self
            .account
            .as_ref()
            .and_then(|account| account.user.as_ref())
            .map(|user| format!("{} (@{})", user.name, user.username));
        column()
            .flex_1()
            .child(
                div()
                    .flex()
                    .justify_between()
                    .items_center()
                    .gap(unit(8.))
                    .border_b_1()
                    .border_color(rgb(palette::SURFACE_EDGE))
                    .px(unit(16.))
                    .py(unit(8.))
                    .child(muted(format!("Signed in as {}", identity.unwrap_or_default())))
                    .child(
                        div()
                            .flex()
                            .gap(unit(8.))
                            .child(
                                secondary("share-refresh-mine", "Refresh My Submissions")
                                    .disabled(self.write.is_some() || self.busy(Lane::Mine))
                                    .on_click(cx.listener(|this, _, _, cx| this.load_mine(false, cx))),
                            )
                            .child(
                                secondary("share-sign-out", if matches!(self.write, Some(Write::SignOut)) { "Signing Out…" } else { "Sign Out" })
                                    .disabled(self.write.is_some())
                                    .on_click(cx.listener(|this, _, window, cx| this.sign_out(window, cx))),
                            ),
                    ),
            )
            .when_some(self.uncertain, |column, operation| {
                let message = if operation.kind() != self.kind {
                    "Switch to the affected resource group to check your submissions."
                } else if self.mine_complete {
                    "Review the refreshed submissions before retrying."
                } else {
                    "Refresh My Submissions and load all pages to verify the outcome before retrying."
                };
                column.child(feedback(false, message))
            })
            .when_some(self.manage_feedback.as_ref(), |column, (success, message)| {
                column.child(feedback(*success, message))
            })
            .child(
                columns()
                    .child(self.table(true, cx))
                    .child(
                        column()
                            .w(if constrained { relative(0.34) } else { unit(320.).into() })
                            .border_l_1()
                            .border_color(rgb(palette::SURFACE_EDGE))
                            .p(unit(16.))
                            .child(caption("SUBMISSION DETAILS"))
                            .child(
                                scroll("share-owned-detail")
                                    .pt(unit(12.))
                                    .child(item.map_or_else(
                                        || muted("Select a submission to view its details."),
                                        |resource| resource_details(resource, false),
                                    )),
                            ),
                    ),
            )
            .when_some(item, |column, item| {
                column.child(
                    div()
                        .flex()
                        .justify_between()
                        .items_center()
                        .gap(unit(8.))
                        .border_t_1()
                        .border_color(rgb(palette::SURFACE_EDGE))
                        .px(unit(16.))
                        .py(unit(8.))
                        .child(muted(format!("Selected  {}", item.name)))
                        .child(
                            Button::new("share-review-remove")
                                .danger()
                                .with_size(Size::Small)
                                .icon(Icon::new(IconName::Trash).size(unit(14.)))
                                .blue_label(if matches!(self.write, Some(Write::Remove)) { "Removing…" } else { "Remove Submission" })
                                .disabled(self.write.is_some() || !self.mutation_available())
                                .on_click(cx.listener(|this, _, window, cx| this.review_remove(window, cx))),
                        ),
                )
            })
    }

    fn export_view(&self, constrained: bool, cx: &Context<Self>) -> Div {
        let initial = self.export.source.as_ref();
        let mut footer = div()
            .flex()
            .flex_col()
            .gap(unit(8.))
            .p(unit(16.))
            .border_t_1()
            .border_color(rgb(palette::SURFACE_EDGE));
        if let Some(message) = &self.export.success {
            footer = footer.child(feedback(true, message));
        }
        if let Some(problem) = &self.export.problem {
            footer = footer.child(feedback(false, problem));
        }
        if self.export.terms {
            footer = footer.child(link(
                "share-accept-terms",
                "Accept Terms on Website",
                ACCEPT_TERMS,
            ));
        }
        if matches!(self.uncertain, Some(Uncertain::Publish(_)))
            || self
                .uncertain_draft
                .as_ref()
                .is_some_and(|draft| draft.kind == self.kind)
        {
            footer = footer.child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(unit(8.))
                    .child(muted(if self.uncertain.is_some() {
                        "Publication outcome is uncertain. Check My Submissions before retrying."
                    } else {
                        "Check My Submissions before publishing this draft again."
                    }))
                    .when(
                        self.uncertain.is_none()
                            && self
                                .uncertain_draft
                                .as_ref()
                                .is_some_and(|draft| draft.kind == self.kind),
                        |row| {
                            row.child(
                                secondary("share-restore-export", "Restore Draft for Review")
                                    .on_click(
                                        cx.listener(|this, _, _, cx| this.restore_uncertain(cx)),
                                    ),
                            )
                        },
                    )
                    .child(
                        secondary("share-check-publish", "Check My Submissions").on_click(
                            cx.listener(|this, _, _, cx| this.select_tab(Tab::Manage, cx)),
                        ),
                    ),
            );
        }
        footer = footer.child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(unit(8.))
                .child(
                    primary(
                        "share-review-publish",
                        if matches!(self.write, Some(Write::Publish)) {
                            "Publishing…"
                        } else {
                            "Publish to Blue Share"
                        },
                    )
                    .icon(Icon::new(IconName::Upload).size(unit(14.)))
                    .disabled(!self.can_publish(cx))
                    .on_click(cx.listener(|this, _, window, cx| this.review_publish(window, cx))),
                )
                .child(muted(
                    "Uploads default to CC0 1.0 unless you specify another license.",
                ))
                .child(link("share-terms", "Terms & Licensing", TERMS)),
        );
        columns()
            .child(
                column()
                    .w(if constrained { relative(0.32) } else { unit(288.).into() })
                    .border_r_1()
                    .border_color(rgb(palette::SURFACE_EDGE))
                    .child(section_bar("YOUR LIBRARY ITEMS"))
                    .child(
                        scroll("share-export-library").p(unit(8.)).child(self.library_tree(cx)),
                    ),
            )
            .child(
                column()
                    .flex_1()
                    .bg(rgb(palette::SURFACE))
                    .child(
                        scroll("share-export-form")
                            .p(unit(20.))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(unit(16.))
                                    .max_w(unit(672.))
                                    .child(
                                        div().child(heading("Publish to Blue Share"))
                                            .child(muted("Choose a library item and review what will be shared publicly.")),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(unit(6.))
                                            .p(unit(16.))
                                            .border_1()
                                            .rounded(unit(6.))
                                            .border_color(rgb(palette::SURFACE_EDGE))
                                            .bg(rgb(palette::CANVAS))
                                            .child(caption("SOURCE"))
                                            .child(if self.busy(Lane::Prepare) {
                                                muted("Checking library item…")
                                            } else if let Some(source) = initial {
                                                div()
                                                    .child(heading(source.name.clone()))
                                                    .child(muted(source.blue_type.clone().unwrap_or_else(|| kind_label(source.kind).into())))
                                            } else {
                                                muted("Select an item from your library.")
                                            }),
                                    )
                                    .when_some(initial.filter(|source| !source.description_seed.is_empty()), |form, source| {
                                        form.child(
                                            div().child(caption("SOURCE COMMENTS")).child(
                                                div()
                                                    .id("share-source-comments")
                                                    .max_h(unit(144.))
                                                    .overflow_y_scroll()
                                                    .p(unit(8.))
                                                    .bg(rgb(palette::CANVAS))
                                                    .child(source.description_seed.clone()),
                                            ),
                                        )
                                    })
                                    .child(
                                        div().child("Destination Category *").child(
                                            div()
                                                .id("share-export-categories")
                                                .max_h(unit(160.))
                                                .overflow_y_scroll()
                                                .border_1()
                                                .border_color(rgb(palette::SURFACE_EDGE))
                                                .rounded(unit(4.))
                                                .bg(rgb(palette::CANVAS))
                                                .p(unit(4.))
                                                .child(self.category_tree(true, cx)),
                                        ),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(unit(4.))
                                            .child(
                                                div().flex().justify_between().child("Public Description")
                                                    .child(muted(format!("{} / 65536 bytes", self.description.read(cx).text().len()))),
                                            )
                                            .child(Textarea::new(&self.description).aria_label("Public Description").disabled(self.write.is_some() || self.busy(Lane::Prepare)).blue_text(TextRole::Body)),
                                    ),
                            ),
                    )
                    .child(footer),
            )
    }

    fn library_tree(&self, cx: &Context<Self>) -> Div {
        let mut rows = div().flex().flex_col().gap(unit(1.));
        if let Some(problem) = &self.export.library_error {
            rows = rows.child(retry(
                problem,
                "share-retry-library",
                self.busy(Lane::Library),
                cx.listener(|this, _, _, cx| this.load_library(cx)),
            ));
        }
        let mut stack: Vec<_> = self
            .export
            .library_root
            .iter()
            .map(|node| (0, node))
            .collect();
        while let Some((depth, node)) = stack.pop() {
            let id = node.id.clone();
            let folder = node.node_kind != NodeKind::Item;
            let open = self.export.expanded.contains(&id);
            if open && let Some(children) = self.export.folders.get(&id) {
                stack.extend(children.iter().rev().map(|child| (depth + 1, child)));
            }
            rows = rows.child(
                div().pl(unit(12. * depth.min(12) as f32)).child(
                    row_button(
                        SharedString::from(format!("share-library-{id}")),
                        self.export
                            .selected
                            .as_ref()
                            .is_some_and(|(selected, _)| selected == &id),
                    )
                    .icon(
                        Icon::new(if open {
                            IconName::FolderOpen
                        } else if folder {
                            IconName::Folder
                        } else {
                            IconName::File
                        })
                        .size(unit(14.)),
                    )
                    .blue_label(node.display_name.clone())
                    .disabled(self.write.is_some())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if folder {
                            this.open_folder(id.clone(), cx);
                        } else {
                            this.prepare(&id, cx);
                        }
                    })),
                ),
            );
        }
        rows.when(self.busy(Lane::Library), |rows| {
            rows.child(muted("Loading library items…").p(unit(8.)))
        })
    }

    pub(super) fn show_review(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(review) = &self.review else {
            return;
        };
        let (title, description, public_description, confirm, destructive) = match review {
            Review::Publish {
                name,
                category,
                description,
                ..
            } => {
                let destination = self
                    .categories
                    .iter()
                    .find(|item| item.id == *category)
                    .map_or("the selected category", |item| item.name.as_str());
                (
                    "Publish to Blue Share",
                    format!("Publish “{name}” to {destination}?"),
                    Some(if description.is_empty() {
                        "No public description.".into()
                    } else {
                        description.clone()
                    }),
                    "Publish",
                    false,
                )
            }
            Review::Remove { name, .. } => (
                "Remove Submission",
                format!(
                    "Remove “{name}” from the public listing and downloads? Library copies already imported will remain available."
                ),
                None,
                "Remove",
                true,
            ),
        };
        let weak = cx.weak_entity();
        self.review_id = Some(window.open_dialog(cx, move |dialog, window, _| {
            let escape = weak.clone();
            let cancel = weak.clone();
            let publish = weak.clone();
            crate::style::dialog(dialog)
                .centered()
                .entrance(DialogEntrance::None)
                .w(unit(440.).to_pixels(window.rem_size()))
                .p(unit(16.).to_pixels(window.rem_size()))
                .rounded(unit(8.))
                .bg(rgb(palette::SURFACE))
                .border_color(rgb(palette::SURFACE_EDGE))
                .close_button(false)
                .overlay_closable(false)
                .on_ok(|_, _, _| false)
                .on_cancel(move |_, window, cx| {
                    _ = escape.update(cx, |this, cx| this.close_review(window, cx));
                    false
                })
                .child(
                    div()
                        .debug_selector(|| "share-confirmation".into())
                        .flex()
                        .flex_col()
                        .gap(unit(12.))
                        .child(
                            crate::style::dialog_heading(title).text_color(rgb(palette::EMPHASIS)),
                        )
                        .child(description.clone())
                        .when_some(public_description.clone(), |body, description| {
                            body.child(caption("PUBLIC DESCRIPTION")).child(
                                div()
                                    .id("share-review-description")
                                    .max_h(unit(144.))
                                    .overflow_y_scroll()
                                    .p(unit(8.))
                                    .bg(rgb(palette::CANVAS))
                                    .child(description),
                            )
                        })
                        .child(
                            div()
                                .flex()
                                .justify_end()
                                .gap(unit(8.))
                                .child(secondary("share-cancel-review", "Cancel").on_click(
                                    move |_, window, cx| {
                                        _ = cancel
                                            .update(cx, |this, cx| this.close_review(window, cx));
                                    },
                                ))
                                .child(
                                    Button::new("share-confirm-write")
                                        .with_size(Size::Small)
                                        .when_else(
                                            destructive,
                                            |button| button.danger(),
                                            |button| button.primary(),
                                        )
                                        .blue_label(confirm)
                                        .on_click(move |_, window, cx| {
                                            _ = publish
                                                .update(cx, |this, cx| this.confirm(window, cx));
                                        }),
                                ),
                        ),
                )
        }));
        cx.notify();
    }
}

fn heading(label: impl Into<SharedString>) -> Div {
    div()
        .blue_text(TextRole::Title2)
        .text_color(rgb(palette::EMPHASIS))
        .font_weight(FontWeight::BOLD)
        .child(label.into())
}

fn caption(label: impl Into<SharedString>) -> Div {
    muted(label)
        .blue_text(TextRole::Callout)
        .font_weight(FontWeight::BOLD)
}

fn muted(label: impl Into<SharedString>) -> Div {
    div().text_color(rgb(palette::MUTED)).child(label.into())
}

fn center(content: Div) -> Div {
    columns()
        .items_center()
        .justify_center()
        .p(unit(16.))
        .child(content)
}

fn waiting(label: impl Into<SharedString>) -> Div {
    div()
        .h(unit(128.))
        .flex()
        .items_center()
        .justify_center()
        .text_center()
        .px(unit(12.))
        .child(muted(label).w_full().min_w_0().whitespace_normal())
}

fn card(width: f32) -> Div {
    div()
        .w_full()
        .max_w(unit(width))
        .p(unit(24.))
        .flex()
        .flex_col()
        .gap(unit(14.))
        .rounded(unit(8.))
        .border_1()
        .border_color(rgb(palette::SURFACE_EDGE))
        .bg(rgb(palette::SURFACE))
        .shadow_md()
}

fn columns() -> Div {
    div().flex().flex_1().min_h_0().min_w_0().overflow_hidden()
}

fn column() -> Div {
    div()
        .flex()
        .flex_col()
        .min_h_0()
        .min_w_0()
        .bg(rgb(palette::CANVAS))
}

fn scroll(id: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .flex_1()
        .min_h_0()
        .min_w_0()
        .overflow_y_scroll()
}

fn section_bar(label: impl Into<SharedString>) -> Div {
    div()
        .flex()
        .items_center()
        .flex_shrink_0()
        .px(unit(14.))
        .py(unit(8.))
        .border_b_1()
        .border_color(rgba(palette::DIVIDER))
        .child(caption(label))
}

fn segmented() -> Div {
    div()
        .flex()
        .items_center()
        .p(unit(2.))
        .rounded(unit(6.))
        .border_1()
        .border_color(rgba(palette::DIVIDER))
        .bg(rgb(palette::CANVAS))
}

fn segment(id: &'static str, label: &'static str, selected: bool) -> Button {
    Button::new(id)
        .ghost()
        .with_size(Size::Small)
        .px(unit(12.))
        .h(unit(24.))
        .blue_text(TextRole::Body)
        .when(selected, |button| button.bg(rgb(palette::SELECTED_TAB)))
        .blue_label(label)
}

fn row_button(id: impl Into<ElementId>, selected: bool) -> Button {
    Button::new(id)
        .ghost()
        .with_size(Size::Small)
        .w_full()
        .h(unit(28.))
        .justify_start()
        .when(selected, |button| button.bg(rgb(palette::SELECTED_TAB)))
}

fn primary(id: &'static str, label: &'static str) -> Button {
    Button::new(id)
        .primary()
        .with_size(Size::Small)
        .blue_label(label)
}

fn secondary(id: &'static str, label: &'static str) -> Button {
    Button::new(id)
        .outline()
        .with_size(Size::Small)
        .bg(rgb(palette::SURFACE))
        .blue_label(label)
}

fn link(id: &'static str, label: &'static str, url: &'static str) -> Button {
    Button::new(id)
        .ghost()
        .with_size(Size::Small)
        .text_color(rgb(palette::PRIMARY))
        .blue_label(label)
        .on_click(move |_, _, cx| cx.open_url(url))
}

fn retry(
    message: &str,
    id: &'static str,
    busy: bool,
    callback: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Div {
    div()
        .flex()
        .flex_col()
        .items_start()
        .gap(unit(8.))
        .child(
            div()
                .text_color(rgb(palette::DANGER))
                .child(message.to_owned()),
        )
        .child(secondary(id, "Retry").disabled(busy).on_click(callback))
}

fn feedback(success: bool, message: &str) -> Div {
    div()
        .p(unit(8.))
        .rounded(unit(4.))
        .bg(if success {
            rgba(palette::SELECTION)
        } else {
            rgb(palette::DANGER).opacity(0.1)
        })
        .text_color(if success {
            rgb(palette::FOREGROUND)
        } else {
            rgb(palette::DANGER)
        })
        .child(message.to_owned())
}

fn table_cells(
    name: impl Into<SharedString>,
    second: impl Into<SharedString>,
    date: impl Into<SharedString>,
) -> Div {
    div()
        .w_full()
        .flex()
        .text_left()
        .px(unit(16.))
        .py(unit(8.))
        .border_b_1()
        .border_color(rgba(palette::FAINT_DIVIDER))
        .gap(unit(8.))
        .child(div().flex_1().min_w_0().truncate().child(name.into()))
        .child(muted(second).w(relative(0.30)).truncate())
        .child(muted(date).w(relative(0.23)).truncate())
}

fn date(resource: &ShareResource) -> &str {
    resource
        .created_at
        .as_deref()
        .and_then(|date| date.get(..10))
        .unwrap_or("—")
}

fn kind_label(kind: ShareKind) -> &'static str {
    match kind {
        ShareKind::Instrument => "Instrument",
        ShareKind::Effect => "Effect",
        ShareKind::SoundObject => "SoundObject",
    }
}

fn resource_details(resource: &ShareResource, public: bool) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(unit(12.))
        .child(
            div()
                .child(heading(resource.name.clone()))
                .when(public, |header| {
                    header.child(muted(format!(
                        "Submitted by {} (@{})",
                        resource.author.name, resource.author.username
                    )))
                }),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(unit(4.))
                .child(muted(format!("Category  {}", resource.category.name)))
                .when_some(resource.blue_type.as_ref(), |details, blue_type| {
                    details.child(muted(format!("Type  {blue_type}")))
                })
                .when_some(resource.created_at.as_ref(), |details, created| {
                    details.child(muted(format!("Created  {created}")))
                }),
        )
        .child(
            div().child(caption("Description")).child(
                div().pt(unit(6.)).child(
                    resource
                        .description
                        .as_deref()
                        .unwrap_or("No description provided.")
                        .to_owned(),
                ),
            ),
        )
}
