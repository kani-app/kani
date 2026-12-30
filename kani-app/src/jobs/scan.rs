use futures::StreamExt as _;

use crate::events::{AppEvent, RefreshKind, RefreshProgressEvent};
use crate::ids::MangaId;
use crate::jobs::error::JobError;
use crate::jobs::framework::{BackgroundJob, JobContext, JobId, JobPriority};

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ScanTrigger {
    #[serde(alias = "auto")]
    Schedule,
    #[serde(other)]
    Manual,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct ScanJob {
    id: JobId,
    manga_ids: Vec<i64>,
    trigger: ScanTrigger,
    #[serde(default)]
    series: Option<String>,
}

impl ScanJob {
    pub fn new(manga_ids: Vec<MangaId>, trigger: ScanTrigger) -> Self {
        Self {
            id: JobId::new_v4(),
            manga_ids: manga_ids.into_iter().map(|id| id.0).collect(),
            trigger,
            series: None,
        }
    }

    pub fn one(manga_id: MangaId, name: String) -> Self {
        Self {
            series: Some(name),
            ..Self::new(vec![manga_id], ScanTrigger::Manual)
        }
    }
}

impl BackgroundJob for ScanJob {
    const JOB_TYPE: &'static str = "library_scan";
    type Output = usize;

    fn id(&self) -> JobId {
        self.id
    }

    fn description(&self) -> String {
        match (&self.series, self.trigger) {
            (Some(name), _) => format!("Scan {name} for new chapters"),
            (None, ScanTrigger::Schedule) => {
                format!("Scheduled scan ({} series)", self.manga_ids.len())
            }
            (None, ScanTrigger::Manual) => format!("Scan ({} series)", self.manga_ids.len()),
        }
    }

    fn priority(&self) -> JobPriority {
        match self.trigger {
            ScanTrigger::Schedule => JobPriority::Low,
            ScanTrigger::Manual => JobPriority::Normal,
        }
    }

    async fn run(self: Box<Self>, ctx: JobContext) -> Result<usize, JobError> {
        let svc = ctx.service();
        let announce = |event| {
            if self.series.is_none() {
                let _ = svc.refresh_tx.send(AppEvent::Refresh(event));
            }
        };
        let total = self.manga_ids.len();
        let manga_ids: Vec<MangaId> = self.manga_ids.iter().copied().map(MangaId).collect();
        let names = svc.series_names(&manga_ids).await;
        announce(RefreshProgressEvent::Started {
            kind: RefreshKind::Scan,
            total,
            manga_ids: manga_ids.clone(),
        });

        let mut checks = futures::stream::iter(manga_ids)
            .map(|id| {
                let svc = svc.clone();
                async move { (id, svc.check_manga(id).await) }
            })
            .buffer_unordered(ctx.concurrency.scan_concurrency.max(1));

        let (mut completed, mut failed, mut found) = (0usize, 0usize, 0usize);
        let mut last_error = None;
        loop {
            let (manga_id, result) = tokio::select! {
                () = ctx.cancel.cancelled() => break,
                next = checks.next() => match next {
                    Some(check) => check,
                    None => break,
                },
            };
            completed += 1;
            let new_chapters = result.as_ref().map_or(0, Vec::len);
            found += new_chapters;
            if let Err(e) = &result {
                failed += 1;
                last_error = Some(e.to_string());
            }
            announce(RefreshProgressEvent::MangaRefreshed {
                kind: RefreshKind::Scan,
                manga_id,
                manga_name: names
                    .get(&manga_id)
                    .cloned()
                    .unwrap_or_else(|| manga_id.to_string()),
                completed,
                total,
                success: result.is_ok(),
                new_chapters: u32::try_from(new_chapters).unwrap_or(u32::MAX),
            });
            ctx.progress
                .report(completed as u64, total as u64, "")
                .await;
        }
        drop(checks);
        announce(RefreshProgressEvent::Completed {
            kind: RefreshKind::Scan,
            total: completed,
            failed,
        });

        if ctx.cancel.is_cancelled() {
            return Err(JobError::Cancelled);
        }
        if self.trigger == ScanTrigger::Schedule {
            svc.tidy_after_scheduled_scan().await;
        }
        match last_error {
            Some(reason) if self.series.is_some() => Err(JobError::Scan(reason)),
            _ => Ok(found),
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn a_scan_queued_by_the_previous_version_still_runs() {
        for trigger in ["manual", "auto"] {
            let queued = format!(
                r#"{{"id":"{}","manga_ids":[4,7],"trigger":"{trigger}"}}"#,
                JobId::new_v4()
            );
            let job: ScanJob = serde_json::from_str(&queued).unwrap();
            assert_eq!(job.manga_ids, [4, 7]);
            assert_eq!(job.trigger == ScanTrigger::Schedule, trigger == "auto");
        }
    }
}
