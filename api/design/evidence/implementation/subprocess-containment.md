# Bounded subprocess containment

All external command paths now use `src/subprocess.rs`:

- ffprobe/ffmpeg inspection, decode and normalization (`src/media`);
- tag probe and fingerprint (`fpcalc`);
- artwork probe/generation;
- DecentDB CLI adapter;
- storage `df` capacity probe.

The helper drains stdout and stderr concurrently into bounded buffers, polls a
deadline and cancellation predicate, kills/reaps on timeout/cancel, and reports
truncation. Structured output that exceeds its limit is rejected rather than
parsed as partial JSON.

Verified with deterministic `sh` fixtures: 1 MB stdout, 1 MB stderr, simultaneous
long lines, non-terminating child ignoring TERM, cancellation, and unsuccessful
exit with stderr preserved. No remaining `wait_with_output` or unbounded
`.output()` call exists in `src/`.
