//! The title input belongs to the login. Its original template and Save
//! capability belong to one mounted request owner.
use super::*;
use crate::telemetry_dashboard::station_settings_request::Factory;

#[derive(Clone, Copy)]
pub(super) struct Controls {
    pub(super) requests: Factory,
    pub(super) document: Signal<Document>,
    pub(super) busy: Signal<bool>,
    pub(super) message: Signal<String>,
    pub(super) read_status: Signal<ReadStatus>,
}

#[derive(Clone)]
pub(super) enum Draft {
    Editing {
        value: Document,
        grants: u64,
        scope: String,
        controls: Controls,
    },
    Titles(Vec<(String, String)>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Retirement {
    GrantRefresh,
    ConnectionOrPolicy,
}
// If two changes arrived between renders, an intervening demotion is
// indistinguishable from two harmless refreshes. Discard the local text.
pub(super) fn observed_grants(previous: u64, current: u64) -> bool {
    previous == current || previous.checked_add(1) == Some(current)
}

fn retirement(
    grants: u64,
    current_grants: u64,
    scope: &str,
    current_scope: &str,
) -> Option<Retirement> {
    if grants != current_grants {
        Some(Retirement::GrantRefresh)
    } else if scope != current_scope {
        Some(Retirement::ConnectionOrPolicy)
    } else {
        None
    }
}

impl Draft {
    pub(super) fn open(value: Document, grants: u64, scope: String, controls: Controls) -> Self {
        Self::Editing {
            value,
            grants,
            scope,
            controls,
        }
    }

    pub(super) fn retirement(
        &self,
        current_grants: u64,
        current_scope: &str,
    ) -> Option<Retirement> {
        let Self::Editing { grants, scope, .. } = self else {
            return None;
        };
        retirement(*grants, current_grants, scope, current_scope)
    }

    pub(super) fn keep_titles(&mut self) {
        if let Self::Editing { value, .. } = self {
            *self = Self::titles_from(value);
        }
    }

    fn titles_from(value: &Document) -> Self {
        Self::Titles(
            value
                .checklists
                .iter()
                .map(|list| (list.id.clone(), list.title.clone()))
                .collect(),
        )
    }

    fn document(&self) -> Option<&Document> {
        match self {
            Self::Editing { value, .. } => Some(value),
            Self::Titles(_) => None,
        }
    }
    fn document_mut(&mut self) -> Option<&mut Document> {
        match self {
            Self::Editing { value, .. } => Some(value),
            Self::Titles(_) => None,
        }
    }
    fn set_title(&mut self, index: usize, text: String) {
        let title = match self {
            Self::Editing { value, .. } => {
                value.checklists.get_mut(index).map(|list| &mut list.title)
            }
            Self::Titles(rows) => rows.get_mut(index).map(|(_, title)| title),
        };
        if let Some(title) = title {
            *title = text;
        }
    }
}

// Both states render the same keyed article and title input. Dioxus can
// therefore leave the browser's focus, selection range and direction intact.
pub(super) fn view(mut draft: Signal<Option<Draft>>, login: u64) -> Element {
    let Some(open) = draft.read().clone() else {
        return rsx! {};
    };
    let (edit, controls, busy) = match open {
        Draft::Editing {
            value, controls, ..
        } => {
            let current = controls.requests.current()
                && controls
                    .read_status
                    .try_read()
                    .is_ok_and(|status| status.is_current());
            (
                value,
                current.then_some(controls),
                controls.busy.try_read().is_ok_and(|busy| *busy),
            )
        }
        Draft::Titles(titles) => (
            Document {
                checklists: titles
                    .into_iter()
                    .map(|(id, title)| Checklist {
                        id,
                        title,
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            },
            None,
            false,
        ),
    };
    rsx! {
       section {class:"gs26-checklist-editor","aria-label":"Checklist administration",
        h3 {"Checklist administration"}
        if controls.is_some() {
        label {input {r#type:"checkbox",checked:edit.enforce_before_launch,disabled:busy,onchange:move|e|{if let Some(d)=draft.write().as_mut().and_then(Draft::document_mut){d.enforce_before_launch=e.checked();}}}"Require selected checklists before launch"}
        p {"Changing text or its test link resets completion. Manual checks do not run valves or bypass interlocks."}
        }
        for (list_key, (index,list)) in crate::telemetry_dashboard::list_keys::keyed(edit.checklists.iter().enumerate(), |(_, list)| list.id.to_string()) {
         article {key:"{list_key}",
          label {"Checklist name" input {value:list.title.clone(),maxlength:"120",disabled:busy,oninput:move|e|{if login == crate::auth::login_generation() && crate::auth::is_admin() {
            if let Some(d) = draft.write().as_mut(){ d.set_title(index, e.value()); }
          }}}}
          if let Some(Controls {mut message,..}) = controls {
          label {input {r#type:"checkbox",checked:list.required_before_launch,disabled:busy,onchange:move|e|{if let Some(d)=draft.write().as_mut().and_then(Draft::document_mut){d.checklists[index].required_before_launch=e.checked();}}}"Required before launch"}
          for (item_key, (item_index,item)) in crate::telemetry_dashboard::list_keys::keyed(list.items.iter().enumerate(), |(_, item)| item.id.to_string()) {
           div {class:"gs26-checklist-edit-item",key:"{item_key}",
            input {"aria-label":"Checklist item",value:item.text.clone(),maxlength:"500",disabled:busy,oninput:move|e|{if let Some(d)=draft.write().as_mut().and_then(Draft::document_mut){d.checklists[index].items[item_index].text=e.value();}}}
            label {"Complete after"
             select {"aria-label":"Complete after",value:item.complete_on.clone().unwrap_or_default(),disabled:busy,onchange:move |e|{if let Some(d)=draft.write().as_mut().and_then(Draft::document_mut){let value=e.value();d.checklists[index].items[item_index].complete_on=(!value.is_empty()).then_some(value);}},
              option {value:"","Manual check"}
              option {value:"valve_self_test","Valve self-test passes"}
              option {value:"nitrogen_test","Nitrogen test passes"}
              option {value:"fill_target","Fill target reached"}
             }
            }
            button {disabled:busy,onclick:move |_|{if let Some(d)=draft.write().as_mut().and_then(Draft::document_mut){d.checklists[index].items.remove(item_index);}},"Remove item"}
           }
          }
          div {class:"gs26-checklist-tools",
           button {disabled:busy,onclick:move |_|{match id(){Ok(id)=>if let Some(d)=draft.write().as_mut().and_then(Draft::document_mut){d.checklists[index].items.push(Item{id,text:"New item".into(),..Default::default()})},Err(e)=>message.set(e)}},"Add item"}
           button {disabled:busy,onclick:move |_|{if let Some(d)=draft.write().as_mut().and_then(Draft::document_mut){d.checklists.remove(index);}},"Remove checklist"}
          }
          }
         }
        }
        div {class:"gs26-checklist-tools",
         if let Some(Controls {requests,mut document,busy:mut pending,mut message,..}) = controls {
         button {disabled:busy,onclick:move |_|{match id(){Ok(id)=>if let Some(d)=draft.write().as_mut().and_then(Draft::document_mut){d.checklists.push(Checklist{id,title:"New checklist".into(),..Default::default()})},Err(e)=>message.set(e)}},"Add checklist"}
         button {disabled:busy,onclick:move |_|{
             if login != crate::auth::login_generation() || !crate::auth::is_admin() || !requests.current() { return; }
             let Some(request)=draft.peek().as_ref().and_then(Draft::document).cloned() else {return};
             pending.set(true);
             spawn(async move{let result=requests.post::<Document,Document>("/api/checklists",&request).await; if !requests.current(){return;} match result {Ok(value)=>{document.set(value);draft.set(None);message.set("Checklists saved".into());},Err(error)=>message.set(error)}pending.set(false);});
         },"Save changes"}
         } else {p {class:"gs-disabled-reason","Cancel and reopen to save changes."}}
         button {disabled:busy,onclick:move |_|{draft.set(None);if let Some(mut c)=controls {c.message.set(String::new());}},"Cancel"}
        }
       }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inventory() -> Document {
        Document {
            revision: 12,
            checklists: ["one", "two"]
                .into_iter()
                .map(|key| Checklist {
                    id: key.into(),
                    title: "Desk list".into(),
                    items: vec![Item {
                        text: "Private notes".into(),
                        ..Default::default()
                    }],
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }
    }

    #[test]
    fn only_a_grant_refresh_preserves_the_local_titles() {
        assert_eq!(retirement(3, 3, "first", "first"), None);
        assert_eq!(
            retirement(3, 3, "first", "second"),
            Some(Retirement::ConnectionOrPolicy)
        );
        assert_eq!(
            retirement(3, 4, "first", "first"),
            Some(Retirement::GrantRefresh)
        );
        assert_eq!(
            retirement(3, 4, "first", "second"),
            Some(Retirement::GrantRefresh)
        );
    }

    #[test]
    fn an_unseen_grant_transition_cannot_reveal_a_form_after_repromotion() {
        assert!(observed_grants(3, 3));
        assert!(observed_grants(3, 4));
        assert!(!observed_grants(3, 5));
        assert!(!observed_grants(4, 3));
    }

    #[test]
    fn retained_titles_remain_distinct_and_cannot_become_a_save_request() {
        let mut retained = Draft::titles_from(&inventory());
        retained.set_title(1, "Pencil notes".into());
        assert!(retained.document().is_none() && retained.document_mut().is_none());
        retained.keep_titles();
        assert!(matches!(retained, Draft::Titles(ref rows) if rows == &[
            ("one".to_owned(), "Desk list".to_owned()), ("two".to_owned(), "Pencil notes".to_owned()),
        ]));
    }

    #[test]
    fn retained_editor_renders_the_names_and_local_cancel_only() {
        let mut dom = VirtualDom::new(|| {
            let draft = use_signal(|| Some(Draft::titles_from(&inventory())));
            view(draft, 1)
        });
        dom.rebuild_in_place();
        let html = dioxus::ssr::render(&dom);
        assert_eq!(html.matches("Checklist name").count(), 2, "{html}");
        assert!(html.contains("Cancel") && html.contains("Desk list"));
        for retired in [
            "Private notes",
            "Save changes",
            "Checklist item",
            "Add checklist",
        ] {
            assert!(!html.contains(retired), "{html}");
        }
    }
}
