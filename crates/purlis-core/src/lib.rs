// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! charter's core, shared by the desktop app and the `charter` binary.

pub mod acp;
pub mod active;
pub mod activity;
pub mod adopt;
pub mod alerts;
pub mod applog;
pub mod appstate;
pub mod artifact;
pub mod askoutcome;
pub mod askrisk;
pub mod askwait;
pub mod attendance;
pub mod autosave;
pub mod awareness;
pub mod background;
#[cfg(any(test, feature = "test-support"))]
pub mod bless;
pub mod boundedrun;
pub mod branchgit;
pub mod briefing;
pub mod brokered;
pub mod browsertools;
pub mod buildslots;
pub mod burst;
pub mod casefold;
pub mod catalogue;
pub mod caught;
pub mod change;
pub mod chatenv;
pub mod chatlookup;
pub mod chatpiece;
pub mod chatrecords;
pub mod chatscreens;
pub mod chatspec;
pub mod chattools;
pub mod checks;
pub mod cistate;
pub mod cliname;
pub mod clipath;
pub mod cloneupdate;
pub mod cloning;
#[cfg(unix)]
pub mod clusterpool;
pub mod codelink;
pub mod commitgate;
pub mod commitguard;
pub mod commitsign;
pub mod committedby;
pub mod compat;
pub mod consentspelling;
pub mod contain;
pub mod conversationmove;
pub mod counts;
pub mod createproject;
pub mod credguard;
pub mod curate;
pub mod curation;
pub mod datahome;
pub mod decider;
pub mod detailedlog;
pub mod diagnostics;
pub mod didnotstart;
pub mod diffscan;
pub mod diskwait;
pub mod dispatch;
pub mod dispatcharrival;
pub mod dispatchaway;
pub mod dispatchchain;
pub mod dispatchdecision;
pub mod dispatchdormant;
pub mod dispatched;
pub mod dispatchgrant;
pub mod dispatchguard;
pub mod dispatchlimits;
pub mod dispatchliveness;
pub mod dispatchmode;
pub mod dispatchnever;
pub mod dispatchplace;
pub mod dispatchpool;
pub mod dispatchprofiles;
pub mod dispatchqueue;
pub mod dispatchrecord;
pub mod dispatchrestart;
pub mod dispatchroad;
pub mod dispatchstanding;
pub mod dispatchstart;
pub mod dispatchtalk;
pub mod dispatchunattended;
pub mod dispatchwaits;
pub mod dispatchwants;
pub mod dispatchwithin;
#[cfg(unix)]
pub mod dockercontext;
pub mod dockerpool;
pub mod docsrc;
pub mod doctor;
pub mod doing;
#[cfg(unix)]
pub mod driver;
/// The terminal engine, from the crate that holds it without the rest of the core (#1995).
pub use purlis_terminal::engine;
pub mod askrules;
pub mod askshown;
pub mod browserfiles;
pub mod browserlimits;
#[cfg(unix)]
pub mod browserlogins;
pub mod browserposture;
pub mod browserproof;
pub mod browsers;
pub mod browsersatquit;
pub mod browsertimeline;
pub mod enforcement;
pub mod envvar;
pub mod eventlog;
pub mod executor;
pub mod extension;
pub mod fence;
pub mod filelock;
pub mod files;
pub mod finished;
pub mod firstrun;
pub mod firsttask;
pub mod floorguard;
pub mod foldermoved;
pub mod footer;
pub mod footerclaim;
pub mod forge;
pub mod forgelock;
pub mod forgewire;
pub mod forklock;
pub mod getproject;
pub mod gitbroker;
pub mod gitconfig;
pub mod githooks;
pub mod gitpolicy;
pub mod gitstate;
pub mod glrefresh;
pub mod glstate;
pub mod guardcaps;
pub mod guardcmd;
pub mod guardseen;
pub mod guest;
pub mod halt;
pub mod handback;
pub mod handed;
pub mod handoff;
pub mod handoffguard;
pub mod harness;
pub mod harness_card;
pub mod harness_declaration;
pub mod harness_icon;
pub mod harness_plugin;
#[cfg(unix)]
pub(crate) mod held;
pub mod heldact;
pub mod heredoc;
pub mod hibernateafter;
pub mod hibernatedscreens;
pub mod homechats;
pub mod homenumbers;
#[cfg(unix)]
pub mod homeprojects;
pub mod homereturns;
#[cfg(unix)]
pub mod hookchannel;
pub mod hookreg;
pub mod hookstate;
pub mod hookwire;
pub mod hostedchats;
pub mod hostlog;
pub mod hostsocket;
pub mod hoststart;
mod httpspost;
pub mod humanedit;
pub mod inboxupdates;
pub mod instructions;
pub mod inventory;
pub(crate) mod keptscreen;
pub mod layer;
pub mod leakguard;
pub mod leftovers;
pub mod leftwork;
pub(crate) mod lfsupload;
pub mod lineageroot;
#[cfg(test)]
mod lineartime;
#[cfg(unix)]
pub mod linkkey;
pub mod livesub;
pub mod localproject;
pub mod loginask;
#[cfg(unix)]
pub mod loginitem;
pub mod loginstart;
pub mod looping;
pub mod machine;
pub mod manifest;
pub mod marksmoved;
pub mod mdsection;
pub mod measure;
pub mod memorypressure;
pub mod memscope;
pub mod memstore;
pub mod mergehold;
pub mod mergequeued;
pub mod names;
pub mod netlog;
#[cfg(unix)]
pub mod networktry;
pub mod news;
pub mod noharness;
pub mod noterminal;
pub mod oldspelling;
pub mod onboarding;
pub mod opencode;
pub mod openfiles;
pub mod opening;
pub mod outputscleared;
pub mod ownwork;
pub mod panel;
pub mod panelinks;
pub mod panicend;
pub mod paramword;
pub mod personacmd;
pub mod personagate;
pub mod personagrant;
pub mod personamark;
pub mod personaprofile;
pub mod personas;
pub mod personaverbs;
pub mod phoneroute;
pub mod pickerstamp;
pub mod piececlaim;
pub mod piececmd;
pub mod pieces;
pub mod pieceupdate;
pub mod plainlead;
pub mod plane;
pub mod planechange;
pub mod planegit;
pub mod planemodel;
pub mod planeroot;
pub mod planesave;
pub mod plugin;
pub mod plugin_install;
#[cfg(unix)]
pub mod poolcode;
#[cfg(unix)]
pub mod pooldisk;
#[cfg(unix)]
pub mod poollimits;
pub mod poollogins;
#[cfg(unix)]
pub mod poolroom;
#[cfg(unix)]
pub mod pools;
#[cfg(unix)]
pub mod poolsetup;
pub mod poolstatus;
pub mod prerequisites;
pub mod pressing;
pub mod process;
pub mod profiles;
pub mod profilesignin;
pub mod profilestore;
pub mod profiletrust;
pub mod programs;
#[cfg(unix)]
pub mod programtrust;
pub mod projectgate;
pub mod projectgit;
pub mod projectindex;
pub mod promptline;
pub mod proposed;
pub mod proseguard;
pub mod provenance;
pub mod prune;
pub mod publishproject;
pub mod pulledimages;
pub mod pushasks;
pub mod pyjson;
pub mod pypath;
pub mod pyrepr;
pub mod ramclass;
pub mod recall;
pub mod reference;
pub mod refguard;
pub mod rekey;
pub mod removalask;
pub mod renamelocal;
pub mod reopen;
pub mod repocmd;
pub mod repofolder;
pub mod repoinstructions;
pub mod repolist;
pub mod report;
pub mod repos;
pub mod reposave;
pub mod reposmodel;
pub mod requestended;
pub mod restartends;
pub mod rested;
pub mod retention;
pub mod rewrite;
pub mod rootupdate;
pub mod roster;
pub mod rulespelling;
pub mod runnercursors;
pub mod runnerhome;
#[cfg(unix)]
pub mod runnerhost;
#[cfg(unix)]
pub mod runnerhours;
#[cfg(unix)]
pub mod runnerimage;
pub mod runnerinstall;
pub mod runnerlines;
#[cfg(unix)]
pub mod runnerlink;
pub mod runnermemory;
#[cfg(unix)]
pub mod runners;
pub mod runnertaint;
pub mod runnerwrite;
pub mod safesvg;
pub mod sandbox;
pub mod sandboxblock;
pub mod savefix;
pub mod scaffold;
pub mod scanallow;
pub mod secretfill;
pub mod secrets;
pub mod secretshape;
#[cfg(unix)]
pub mod separate;
/// A program in its own pseudo-terminal, from the crate that holds it without the rest of the
/// core (#1995).
pub use purlis_terminal::session;
pub mod sessionrecord;
pub mod sessionresume;
pub mod settings;
pub mod shellexpand;
pub mod shellguard;
pub mod shellseg;
pub mod shellsubst;
pub mod shellwrap;
pub mod shown;
pub mod signingsetup;
pub mod silence;
pub mod skillprompt;
pub mod skills;
pub mod skillspan;
pub mod skilltools;
pub mod skilluse;
pub mod slowlog;
pub mod spelledtime;
pub mod sshroute;
pub mod staleclone;
pub mod standings;
pub mod start;
pub mod state;
pub(crate) mod steer;
pub mod stops;
pub mod stuck;
pub mod sweep;
pub mod taskchanges;
pub mod taskdisk;
pub mod taskreport;
pub mod template;
pub mod terminalsignins;
pub mod tlsroute;
// Public, and not `cfg(test)`: the integration tests of every crate copy the fixture planes
// through it (#2089). Nothing in the product calls it.
#[doc(hidden)]
pub mod testfixture;
#[cfg(test)]
mod testgit;
#[cfg(all(test, unix))]
mod testmulticall;
// Public, and not `cfg(test)`, for one reason: purlis-core's integration tests are separate
// crates, and they re-run themselves through it (charter-app#267). Nothing in the product
// calls it.
#[doc(hidden)]
pub mod testrun;
pub mod theme;
pub mod themechat;
pub mod themepreview;
#[cfg(unix)]
pub mod tipsfetched;
pub mod tomlmerge;
pub mod toolgate;
pub mod toolhooks;
pub mod touching;
pub mod trace;
pub mod tui;
pub mod unknownkeys;
pub mod updates;
pub mod usage;
pub mod usagedata;
pub mod version;
pub mod waitingwords;
pub mod wakeline;
pub mod wallclock;
#[cfg(unix)]
pub mod windowline;
#[cfg(unix)]
pub mod windownames;
pub mod windowonly;
pub mod windowprefs;
pub mod wiring;
pub mod work;
pub mod workspaces;
pub mod worktree;
pub mod writecheck;
pub mod wscmd;
pub mod wslayer;
pub mod youreditor;
