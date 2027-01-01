### Fixed

- **A push no longer slips in while a request is on its way to the merge queue.** A chat's push to
  the request's branch waits from before purlis sends the enqueue, and keeps waiting if the forge
  never answers. If purlis can't write its list of queued requests, the enqueue waits for your
  press. A push also waits while your own press is at the forge (#11202).
- **A chat can't set a branch to be deleted on merge when purlis can't tell who pushed it** (#11202).
- **A chat's merge of work more than one step below it is held at once on GitLab**, without asking
  GitLab about merge trains first (#11202).
