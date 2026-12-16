//! Saved station samples, indexed once per bounded window. A seek never
//! borrows the last frame of the previous window while its own page loads.
use super::{
    super::saved_replay::{self, Frame, Sample, WINDOW_MS},
    archive::Loaded,
};
use dioxus::prelude::*;
use std::{collections::BTreeMap, rc::Rc};

#[derive(Default)]
struct Page {
    from: i64,
    to: i64,
    series: BTreeMap<(String, String), Vec<Sample>>,
}

impl Page {
    fn index(from: i64, to: i64, rows: Vec<Sample>, seeds: Vec<Sample>) -> Self {
        let mut page = Self {
            from,
            to,
            ..Default::default()
        };
        for row in seeds.into_iter().chain(rows) {
            page.series
                .entry((row.data_type.clone(), row.sender_id.clone()))
                .or_default()
                .push(row);
        }
        for rows in page.series.values_mut() {
            rows.sort_by_key(|r| (r.timestamp_ms, r.id));
        }
        page
    }

    fn at(&self, ms: i64) -> Option<Frame> {
        if !(self.from..=self.to).contains(&ms) {
            return None;
        }
        let mut frame = Frame {
            at_ms: ms,
            ..Default::default()
        };
        for (key, rows) in &self.series {
            let p = rows.partition_point(|row| row.timestamp_ms <= ms);
            if let Some(index) = p.checked_sub(1) {
                frame.latest.insert(key.clone(), rows[index].clone());
            }
        }
        Some(frame)
    }
}

fn range(start: i64, end: i64, ms: i64) -> (i64, i64) {
    let offset = ms.clamp(start, end).saturating_sub(start);
    let from = start.saturating_add(offset - offset % (WINDOW_MS + 1));
    (from, from.saturating_add(WINDOW_MS).min(end))
}

pub(super) fn use_samples(
    data: Loaded,
    position: Signal<i64>,
    on_refused: Option<EventHandler<u16>>,
) -> (Rc<Frame>, Option<&'static str>) {
    let start = data.0.start;
    let end = data.0.end;
    let range = use_memo(move || range(start, end, position()));
    let source = data.clone();
    let response = use_resource(move || {
        let source = source.0.clone();
        let (from, to) = range();
        async move {
            let owner = source.owner.as_ref()?;
            let groups = saved_replay::fetch_groups(&source.context, "data");
            let rows = saved_replay::load_window(
                owner.clone(),
                source.context.recording.clone(),
                source.context.upper_id,
                groups,
                from,
                to,
            )
            .await;
            if let Err(saved_replay::WindowError::Access(status)) = &rows
                && owner.is_current()
                && let Some(refused) = on_refused
            {
                refused.call(*status);
                return None;
            }
            Some((
                from,
                rows.map(|(rows, seeds)| Page::index(from, to, rows, seeds)),
            ))
        }
    });
    let at = position();
    if let Some(file) = &data.0.file {
        return (Rc::new(file.frame_at(at)), None);
    }
    let reply = response.read();
    let page = reply
        .as_ref()
        .and_then(Option::as_ref)
        .filter(|(from, _)| *from == range().0);
    let (mut frame, status) = match page {
        Some((_, Ok(page))) => (page.at(at).unwrap_or_default(), None),
        Some((_, Err(_))) => (
            Frame::default(),
            Some("Saved readings are unavailable at this time."),
        ),
        _ => (Frame::default(), Some("Loading saved readings…")),
    };
    frame.at_ms = at;
    frame.ambiguous_types.clone_from(&data.0.ambiguous);
    (Rc::new(frame), status)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn same_time_ids_seeds_and_backwards_seeks_agree_with_the_saved_reader() {
        let sample = |timestamp_ms, id| Sample {
            data_type: "A".into(),
            sender_id: "sensor".into(),
            timestamp_ms,
            id,
            ..Default::default()
        };
        let rows = vec![sample(4, 5), sample(5, 8), sample(4, 4)];
        let seeds = vec![sample(1, 1)];
        let page = Page::index(2, 6, rows.clone(), seeds.clone());
        for at in [6, 2, 4, 5, 3] {
            assert_eq!(
                page.at(at).unwrap(),
                saved_replay::frame_at(&seeds, &rows, at)
            );
        }
        assert!(page.at(1).is_none() && page.at(7).is_none());
    }
    #[test]
    fn pages_are_bounded_inclusive_and_adjacent() {
        assert_eq!(range(20, 20, 20), (20, 20));
        assert_eq!(range(20, 64000, 30019), (20, 30019));
        assert_eq!(range(20, 64000, 30020), (30020, 60019));
        assert_eq!(range(20, 64000, 64000), (60020, 64000));
    }
}
