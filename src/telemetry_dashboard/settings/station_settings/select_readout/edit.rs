//! Save one offered value at the exact catalogue revision that displayed it.
//! The mounted loader owns the request, even when the section changes.
use super::*;
use crate::telemetry_dashboard::settings::setting_confirm;
use std::rc::Rc;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Change {
    pub field: String,
    pub value: String,
    pub revision: u64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) enum Status {
    #[default]
    Ready,
    Confirming,
    Pending(String),
    Recording(String),
    AuditUnconfirmed(String),
    Failed(String, String),
}

impl Status {
    pub(super) fn busy(&self) -> bool {
        !matches!(self, Self::Ready | Self::AuditUnconfirmed(_))
    }
}

#[derive(Debug, PartialEq)]
pub(super) struct Proposal {
    previous: Option<String>,
    check_audit: bool,
    pub(super) from: String,
    pub(super) to: String,
    pub(super) body: Value,
}

impl Catalog {
    pub(super) fn update(&self, change: &Change, granted: bool) -> Option<Proposal> {
        let field = self.fields.iter().find(|f| f.id == change.field)?;
        if self.revision != Some(change.revision) || !field.can_change(self.revision, granted) {
            return None;
        }
        let next = field
            .options
            .iter()
            .position(|o| o.value == change.value && !o.disabled)?;
        let selected = field.selected();
        if selected.is_some_and(|o| o.value == change.value) {
            return None;
        }
        let mut from =
            selected.map_or_else(|| field.missing_label().to_owned(), |o| o.label.clone());
        let mut to = field.options[next].label.clone();
        // The shared dialog compares displayed text and the audit keeps its first
        // 200 characters. Put the position first when those captions look alike.
        let visible = |s: &str| {
            s.chars()
                .take(200)
                .collect::<String>()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
        };
        if visible(&from) == visible(&to) {
            let caption = |index: usize| {
                format!(
                    "Choice {} of {} ({})",
                    index + 1,
                    field.options.len(),
                    field.options[index].label
                )
            };
            if let Some(previous) =
                selected.and_then(|o| field.options.iter().position(|x| x.value == o.value))
            {
                from = caption(previous);
            }
            to = caption(next);
        }
        Some(Proposal {
            check_audit: field.is_motor(),
            previous: field
                .value
                .clone()
                .or_else(|| selected.map(|o| o.value.clone())),
            from,
            to,
            body: json!({"expected_revision": change.revision, "values": { (change.field.clone()): change.value }}),
        })
    }

    pub(super) fn accepted(&self, change: &Change) -> bool {
        self.revision
            .is_some_and(|revision| revision > change.revision)
            && self
                .fields
                .iter()
                .find(|row| row.id == change.field)
                .is_some_and(|row| {
                    // A matching automatic default alone does not acknowledge a write.
                    row.configured
                        && row.value.as_ref() == Some(&change.value)
                        && row
                            .options
                            .iter()
                            .any(|choice| choice.value == change.value)
                })
    }
}

// Other generic choice groups require a unique settings/access row.
pub(super) fn granted(known: &settings_access::Known, id: &str) -> bool {
    let settings_access::Known::Loaded(access) = known else {
        return false;
    };
    let mut rows = access.settings.iter().filter(|row| row.id == id);
    rows.next().is_some_and(|row| row.editable) && rows.next().is_none()
}

pub(super) fn refusal(status: u16, body: &str) -> String {
    choice_notice(body).unwrap_or_else(|| match status {
        409 => "Station choices changed. Reload to see the latest values.".to_owned(),
        401 | 403 => "You cannot change this setting.".to_owned(),
        _ => "Could not save this setting.".to_owned(),
    })
}

impl Observation {
    fn belongs_to(&self, original: &Rc<recording_download::ExportOwner>) -> bool {
        self.owner
            .as_ref()
            .is_some_and(|owner| Rc::ptr_eq(owner, original))
    }

    pub(super) fn review(
        &self,
        change: &Change,
        access: &settings_access::Known,
    ) -> Option<(Proposal, setting_confirm::Declared)> {
        let Read::Loaded(list) = &self.read else {
            return None;
        };
        let field = list.fields.iter().find(|row| row.id == change.field)?;
        let proposal = list.update(change, field.has_grant(access))?;
        let mut declared = setting_confirm::declared_in(access, &change.field);
        if field.is_motor() {
            declared.label = field.label.clone();
            declared.level = setting_confirm::Level::Required;
            const EFFECTS: &str =
                "Predicted values in the burn report, live prediction, reruns and the Simulator.";
            if declared.affects == setting_confirm::SHARED {
                declared.affects = format!("{EFFECTS} Everyone sees the change.");
            } else {
                // Retain any extra scope supplied by the station.
                let text = declared.affects.to_lowercase();
                if ![
                    "predicted",
                    "burn report",
                    "live prediction",
                    "reruns",
                    "simulator",
                ]
                .iter()
                .all(|s| text.contains(s))
                {
                    declared.affects.push(' ');
                    declared.affects.push_str(EFFECTS);
                }
            }
        }
        Some((proposal, declared))
    }
}

pub(super) fn use_writer(mut result: Signal<Option<Observation>>) -> Callback<Change> {
    let factory = station_settings_request::use_factory();
    use_callback(move |change: Change| {
        if !crate::auth::can_view_data() {
            return;
        }
        let Ok(request_owner) = factory.capture() else {
            return;
        };
        let (original, reviewed) = {
            let mut current = result.write();
            let Some(observed) = current.as_mut() else {
                return;
            };
            let Some(owner) = observed.owner.clone() else {
                return;
            };
            if observed.status.busy() || !owner.is_current() {
                return;
            }
            let Some(reviewed) = observed.review(&change, settings_access::ACCESS.peek().current())
            else {
                return;
            };
            observed.status = Status::Confirming;
            (owner, reviewed)
        };
        spawn(async move {
            let still_current = || {
                factory.current()
                    && original.is_current()
                    && crate::auth::can_view_data()
                    && result.try_peek().is_ok_and(|current| {
                        current
                            .as_ref()
                            .filter(|o| o.status == Status::Confirming && o.belongs_to(&original))
                            .and_then(|o| {
                                o.review(&change, settings_access::ACCESS.peek().current())
                            })
                            .as_ref()
                            == Some(&reviewed)
                    })
            };
            let (proposal, declared) = &reviewed;
            let answer = if still_current() {
                setting_confirm::ask_declared(
                    &change.field,
                    declared.clone(),
                    proposal.from.clone(),
                    proposal.to.clone(),
                )
                .await
            } else {
                None
            };
            let answer = answer.filter(|_| still_current());
            let (confirmed, request) = {
                let Ok(mut current) = result.try_write() else {
                    return;
                };
                let Some(observed) = current.as_mut().filter(|o| o.belongs_to(&original)) else {
                    return;
                };
                let Some(confirmed) = answer else {
                    observed.status = Status::Ready;
                    return;
                };
                observed.status = Status::Pending(change.field.clone());
                let request = station_settings_request::put_captured_with_reason::<_, Value>(
                    PATH,
                    &proposal.body,
                    Ok(request_owner),
                    refusal,
                );
                (confirmed, request)
            };
            let reply = request.await;
            if !factory.current() || !original.is_current() {
                return;
            }
            let Ok(mut current) = result.try_write() else {
                return;
            };
            let Some(observed) = current.as_mut().filter(|o| o.belongs_to(&original)) else {
                return;
            };
            match reply.and_then(Catalog::from_wire) {
                Ok(list) if list.accepted(&change) => {
                    observed.read = Read::Loaded(list);
                    if !proposal.check_audit {
                        observed.status = Status::Ready;
                        confirmed.record();
                        return;
                    }
                    // The PUT succeeded. A missing audit must never retry that edit.
                    let Some(audit) = confirmed.audit_request() else {
                        observed.status = Status::AuditUnconfirmed(change.field);
                        return;
                    };
                    let id = change.field;
                    observed.status = Status::Recording(id.clone());
                    drop(current);
                    // Once accepted, logging may outlive the visible panel. The
                    // audit uses its own captured station and session. Never
                    // deliver a late response to another mounted observation.
                    dioxus::core::spawn_forever(async move {
                        let logged = audit.await.is_ok();
                        if !original.is_current() {
                            return;
                        }
                        let Ok(mut current) = result.try_write() else {
                            return;
                        };
                        if let Some(row) = current.as_mut().filter(|row| row.belongs_to(&original))
                            && matches!(&row.status,Status::Recording(field) if field==&id)
                        {
                            row.status = if logged {
                                Status::Ready
                            } else {
                                Status::AuditUnconfirmed(id)
                            };
                        }
                    });
                }
                Ok(_) => {
                    observed.status = Status::Failed(
                        change.field,
                        "The station did not confirm the choice. Reload to check it.".into(),
                    )
                }
                Err(reason) => observed.status = Status::Failed(change.field, reason),
            }
        });
    })
}
