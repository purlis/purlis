### Changed

- **A milestone's progress in the Work view is the forge's own count.** Each repo's milestones
  are read with their open and closed counts, so a long-running milestone no longer reads lower
  than on the forge where purlis holds only its recent items. Milestones with open items come
  first, before the finished ones; a milestone shared by title across repos names the repos it
  spans; and a screen reader hears each group's count in words, with the groups no longer
  announced as landmarks (#9510).
