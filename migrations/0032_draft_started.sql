-- When the writer picked a draft up, for the progress bar while it writes.
alter table drafts add column if not exists started_at timestamptz;
