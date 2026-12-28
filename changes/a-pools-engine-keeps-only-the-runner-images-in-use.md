### Changed

- **After an update, the runner image nothing uses any more leaves the pool's Docker engine
  (#10755).** purlis removes only an image it pulled itself, by its digest and never by force, once
  no pool, runner or container on that engine uses it, on this machine or on another. An image
  someone else put there stays, and purlis never prunes an engine. An image from before this version
  goes too, where a runner purlis still keeps is of it and the image is purlis's own.
