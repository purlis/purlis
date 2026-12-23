// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A team's cluster, as a driver** (#10264): a runner is a pod a Claim gets from purlis's
//! operator, reached through `kubectl exec -i` (#3292). The pool's own runner is every chat's; a
//! chat given a place of its own has a fresh Claim's, which goes with it (#3709).

use std::sync::Arc;
use std::time::Duration;

use purlis_session_protocol::hostlink::{NotChecked, Pinned, Prepared};

use super::{
    Asleep, Attachment, Driver, Here, Listed, Place, Release, Started, Starting, State, not_kept,
};
use crate::clusterpool::{self, Kubectl};
use crate::pools::{self, VOUCHED_NOW_WITHIN};
use crate::runners::{self, ClusterKept, ClusterPool, Refused};

/// A cluster pool's driver.
pub struct OnACluster {
    here: Here,
    pool: String,
    /// The pool to make, where it is not kept yet.
    adding: Option<Adding>,
}

/// A cluster pool to add: the cluster operator's key as the person pasted it, and how long the
/// operator may take to vouch for its runner.
struct Adding {
    pool: ClusterPool,
    pasted: Option<String>,
    within: Duration,
}

impl OnACluster {
    /// The driver of the pool kept as `pool`.
    pub fn of(here: Here, pool: &str) -> OnACluster {
        OnACluster {
            here,
            pool: pool.to_owned(),
            adding: None,
        }
    }

    /// The driver of `pool`, which [`Driver::prepare`] adds ([`pools::add_cluster`]).
    pub fn adding(
        here: Here,
        pool: ClusterPool,
        pasted: Option<&str>,
        within: Duration,
    ) -> OnACluster {
        OnACluster {
            here,
            pool: pool.name().to_owned(),
            adding: Some(Adding {
                pool,
                pasted: pasted.map(str::to_owned),
                within,
            }),
        }
    }

    fn kubectl(&self) -> Result<Kubectl, Refused> {
        (self.here.kubectl)().map_err(Refused::Other)
    }

    fn no_pool(&self) -> Refused {
        Refused::Other(format!(
            "no cluster pool named {} is on this machine",
            self.pool
        ))
    }

    /// The pool, as it is kept now.
    fn kept_pool(&self) -> Result<ClusterPool, Refused> {
        runners::cluster_pools(&self.here.config)?
            .into_iter()
            .find(|pool| pool.name() == self.pool)
            .ok_or_else(|| self.no_pool())
    }

    /// Every runner of the pool kept now: its own, then each chat's.
    fn runners(&self) -> Result<Vec<ClusterKept>, Refused> {
        let mut kept = runners::cluster_runners(&self.here.config)?;
        kept.extend(runners::fresh_runners(&self.here.config)?);
        kept.retain(|kept| kept.name == self.pool);
        Ok(kept)
    }

    /// The pool and the runner at `place`, as they are kept now.
    fn kept(&self, place: &Place) -> Result<(ClusterPool, ClusterKept), Refused> {
        let kept = self
            .runners()?
            .into_iter()
            .find(|kept| Place::on_a_cluster(kept) == *place)
            .ok_or_else(|| Refused::Other(not_kept(place)))?;
        Ok((self.kept_pool()?, kept))
    }

    /// **[`Driver::attach`] to the runner `kept` of `pool`**. Linking to it never starts anything:
    /// a claim's runner is the cluster's to run.
    pub fn attach_kept(
        &self,
        pool: &ClusterPool,
        kept: &ClusterKept,
    ) -> Result<Attachment, String> {
        let found = (self.here.kubectl)()?;
        let kubectl = pool.kubectl(&found);
        let config = self.here.config.clone();
        let (name, reached) = (kept.link_name(), kept.reached());
        Ok(Attachment {
            program: kubectl.program().to_path_buf(),
            // In its requester's own runner namespace, which every statement it is linked on
            // names (#2055).
            args: kubectl.connect_args(
                &clusterpool::runner_namespace(&kept.claimed.requester),
                &kept.pod,
            ),
            // Before every connection: the pin as it is kept now, followed through a roll and
            // kept again, and the runner vouched for (#3305), still the one this link is for.
            check: Arc::new(move || {
                let now = runners::now();
                pools::before_cluster_link_to(&config, &found, &name, &reached, now)
                    .map_err(not_checked)
            }),
            // Each run of `kubectl exec` is given what every run of this kubectl is (#3292).
            prepare: Arc::new(move || {
                let (env, cleared) = kubectl.environment();
                Ok(Prepared {
                    env,
                    cleared,
                    held: Box::new(()),
                })
            }),
            within: None,
            pinned: kept.pinned.clone(),
        })
    }
}

impl Driver for OnACluster {
    /// Adds the pool and claims its own runner ([`pools::add_cluster`]).
    fn prepare(&self, desktop: &Pinned) -> Result<(), Refused> {
        let config = &self.here.config;
        let Some(adding) = &self.adding else {
            return match runners::cluster_runner_for(config, &self.pool)? {
                Some(_) => Ok(()),
                None => Err(self.no_pool()),
            };
        };
        pools::add_cluster(
            config,
            &self.kubectl()?,
            &adding.pool,
            adding.pasted.as_deref(),
            desktop,
            adding.within,
        )
        .map(drop)
    }

    /// A new chat gets a fresh runner of its own ([`pools::claim_fresh`]), waited for as long as
    /// the pool waits for its operator; one that goes to a place it knows asks for an idle runner
    /// to run again (#3980).
    fn start(&self, chat: &Starting<'_>) -> Result<Started, Refused> {
        let config = &self.here.config;
        match chat {
            Starting::New { chat, of, desktop } => {
                let within = self.kept_pool()?.vouch_wait();
                let kept = pools::claim_fresh(
                    config,
                    &self.kubectl()?,
                    &self.pool,
                    chat,
                    of.clone(),
                    desktop,
                    within,
                )?;
                Ok(Started {
                    place: Place::on_a_cluster(&kept),
                    waits: None,
                })
            }
            Starting::At(place) => {
                let (_, kept) = self.kept(place)?;
                let kubectl = self.kubectl()?;
                Ok(Started {
                    place: (*place).clone(),
                    waits: pools::run_cluster_runner_again(config, &kubectl, &kept.link_name()),
                })
            }
        }
    }

    fn attach(&self, place: &Place, _asleep: Asleep, _device: &str) -> Result<Attachment, String> {
        let (pool, kept) = self.kept(place).map_err(|why| why.to_string())?;
        self.attach_kept(&pool, &kept)
    }

    /// Read from what is kept here: the cluster is not asked.
    fn list(&self) -> Result<Vec<Listed>, Refused> {
        Ok(self
            .runners()?
            .iter()
            .map(|kept| Listed {
                place: Place::on_a_cluster(kept),
                state: State::NotAsked,
            })
            .collect())
    }

    fn runs(&self, place: &Place) -> bool {
        let (Ok((pool, kept)), Ok(kubectl)) = (self.kept(place), self.kubectl()) else {
            return false;
        };
        let claimed = &kept.claimed;
        a_cluster_runner_runs(&pool.kubectl(&kubectl), &claimed.namespace, &claimed.name)
    }

    /// Deletes a chat's own claim, and its runner with it ([`pools::release_fresh`]).
    fn stop(&self, place: &Place) -> Result<(), Refused> {
        match &place.chat {
            Some(chat) => pools::release_fresh(&self.here.config, &self.kubectl()?, chat),
            None => Ok(()),
        }
    }

    /// Nothing: the cluster's operator moves its runners, on its admin's word.
    fn update(&self, _to: &Release<'_>, _desktop: &Pinned) -> Result<Option<Place>, Refused> {
        Ok(None)
    }
}

/// [`Driver::runs`] for the cluster runner of Claim `namespace`/`name`, through `kubectl`: **held
/// to [`VOUCHED_NOW_WITHIN`]** (#8508), as every kubectl read before a link is, and as a remote
/// Docker runner's whole check is ([`super::a_remote_docker_runner_runs`]). A cluster that does
/// not answer in it counts as a runner that does not run, so it is not asked, and a restart's put
/// back does not wait on it.
pub fn a_cluster_runner_runs(kubectl: &Kubectl, namespace: &str, name: &str) -> bool {
    let kubectl = kubectl.clone().within(VOUCHED_NOW_WITHIN);
    matches!(kubectl.is_idle(namespace, name), Ok(false))
}

/// **A cluster runner's check, said to the link** (#3292): a changed runner key or a changed
/// cluster operator key is a changed key, which the window asks the person about.
pub fn not_checked(why: clusterpool::Refused) -> NotChecked {
    use clusterpool::Refused as Not;
    match why {
        Not::KeyChanged { .. } | Not::OperatorKeyChanged { .. } => {
            NotChecked::KeyChanged(why.to_string())
        }
        Not::NotVouched(_) | Not::WaitRanOut(_) | Not::Other(_) => {
            NotChecked::Unreachable(why.to_string())
        }
    }
}
