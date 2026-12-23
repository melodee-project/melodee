-- At most one nightly sweep may be pending or running at a time. The date
-- unique index in 0110 only covers scheduled batches with a non-null date;
-- Run-now sweeps use a null date and need this active-set guard to serialize
-- concurrent scheduler and operator requests.
CREATE UNIQUE INDEX artwork_search_active_nightly_unique
    ON artwork_search_batch ((trigger))
    WHERE trigger = 'nightly'
      AND status IN ('pending', 'running')
      AND cancelled_at IS NULL;
