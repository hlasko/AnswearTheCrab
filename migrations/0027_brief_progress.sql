-- Where a running brief is, for the progress bar: 0..100 and the step's name.
alter table briefs add column if not exists progress smallint not null default 0;
alter table briefs add column if not exists stage text;
