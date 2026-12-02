# Transition from the original Melodee

The original C#/.NET repository is now
[melodee-net](https://github.com/melodee-project/melodee-net). Its history,
releases, issues and user support should remain accessible. The reviewed
[legacy documentation archive](/legacy/) preserves the original website and
historical release information under `/legacy/archive/`; it is documentation for
the .NET implementation, not for this distribution. The new
[melodee](https://github.com/melodee-project/melodee) repository is a new product
distribution; it is not the old source tree renamed back.

Because the original repository name has been reused, old links and clone URLs
may now resolve to this distribution. Existing legacy checkouts should verify
repository identity and explicitly update their remote if appropriate:

```sh
# Run ONLY inside an existing legacy C# checkout after verifying git remote -v.
git remote set-url origin https://github.com/melodee-project/melodee-net.git
```

Old GHCR packages may still exist under `ghcr.io/melodee-project/melodee`. The new
distribution does not use that namespace for any service. Do not overwrite legacy
packages, retag them as new components, or assume they moved with the repository.
Legacy README badges, installation docs, package links, workflow permissions and
website references require an owner-coordinated transition audit.

There is no direct in-place database upgrade from legacy to the new Canonical
Music Architecture. Preserve the legacy system, verify exports/import plans and
use separate database, storage and host/Compose namespace for a migration
rehearsal. Establish Track identity, metadata, favorites, playlists, history,
ratings and unresolved mappings with the authoritative migration tools; never
infer equivalence from names alone. Retire the legacy system only after the owner
accepts the new system's actual library and client evidence.
