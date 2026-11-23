use super::job::{JobId, Phase};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct Lane {
    pub source_device: u64,
    pub target_device: u64,
    pub archive: Option<u64>,
}

pub(super) struct Waiting {
    pub id: JobId,
    pub lane: Option<Lane>,
    pub phase: Phase,
    pub forced: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Decision {
    pub start: Vec<JobId>,
    pub waits: Vec<(JobId, JobId)>,
}

#[must_use]
pub(super) fn decide(oldest_first: &[Waiting]) -> Decision {
    let mut busy: Vec<(Lane, JobId)> = oldest_first
        .iter()
        .filter(|job| job.phase != Phase::Queued && !job.phase.is_over())
        .filter_map(|job| Some((job.lane?, job.id)))
        .collect();
    let mut decision = Decision {
        start: Vec::new(),
        waits: Vec::new(),
    };
    for job in oldest_first.iter().filter(|job| job.phase == Phase::Queued) {
        let holder = job
            .lane
            .and_then(|lane| busy.iter().find(|(taken, _)| *taken == lane))
            .map(|(_, holder)| *holder);
        match holder {
            Some(holder) if !job.forced => decision.waits.push((job.id, holder)),
            _ => {
                decision.start.push(job.id);
                if let Some(lane) = job.lane {
                    busy.push((lane, job.id));
                }
            }
        }
    }
    decision
}

#[cfg(test)]
mod tests {
    use super::*;

    const STICK: Lane = Lane {
        source_device: 1,
        target_device: 9,
        archive: None,
    };
    const DISK: Lane = Lane {
        source_device: 1,
        target_device: 1,
        archive: None,
    };

    fn job(id: u64, lane: Option<Lane>, phase: Phase) -> Waiting {
        Waiting {
            id: JobId(id),
            lane,
            phase,
            forced: false,
        }
    }

    #[test]
    fn one_job_runs_per_device_pair_and_other_pairs_run_beside_it() {
        let jobs = [
            job(1, Some(STICK), Phase::Running),
            job(2, Some(STICK), Phase::Queued),
            job(3, Some(DISK), Phase::Queued),
            job(4, None, Phase::Queued),
            job(5, Some(DISK), Phase::Queued),
        ];
        let decision = decide(&jobs);
        assert_eq!(decision.start, vec![JobId(3), JobId(4)]);
        assert_eq!(
            decision.waits,
            vec![(JobId(2), JobId(1)), (JobId(5), JobId(3))]
        );
    }

    #[test]
    fn start_now_runs_a_job_beside_the_one_holding_its_lane() {
        let mut queued = job(2, Some(STICK), Phase::Queued);
        queued.forced = true;
        let decision = decide(&[job(1, Some(STICK), Phase::Asking), queued]);
        assert_eq!(decision.start, vec![JobId(2)]);
    }
}
