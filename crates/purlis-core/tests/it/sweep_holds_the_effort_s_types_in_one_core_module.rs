// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The sweep's types live in one core module** (R-049, design §3.1, §13 V1): every type
//! design §13 names for V1 is reached from `purlis_core::sweep`, so each later ticket speaks
//! the same names. It is a compile test: it is red while one of them is missing.

use std::any::type_name;

use purlis_core::sweep::{
    Asked, Asker, Because, BranchPolicy, Cleared, Failure, Folder, Kept, Limits, Mark, Mode,
    Records, Recovered, Removal, RemovedLine, Scope, Step, Swept, Trigger,
};

#[test]
fn sweep_holds_the_effort_s_types_in_one_core_module() {
    purlis_core::unsteered!();
    let named = [
        type_name::<Asked<'static>>(),
        type_name::<Asker<'static>>(),
        type_name::<Because>(),
        type_name::<BranchPolicy>(),
        type_name::<Cleared>(),
        type_name::<Failure>(),
        type_name::<Folder>(),
        type_name::<Kept>(),
        type_name::<Limits>(),
        type_name::<Mark>(),
        type_name::<Mode>(),
        type_name::<&dyn Records>(),
        type_name::<Recovered>(),
        type_name::<Removal>(),
        type_name::<RemovedLine>(),
        type_name::<Scope>(),
        type_name::<Step>(),
        type_name::<Swept>(),
        type_name::<Trigger>(),
    ];
    for name in named {
        assert!(name.contains("purlis_core::sweep::"), "{name}");
    }
}
