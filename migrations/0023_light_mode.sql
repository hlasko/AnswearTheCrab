-- Light mode: a cheaper ATP-style harvest (a dozen autocomplete probes,
-- People Also Ask, a short Labs list) with the A-Z sweep fetched on demand.
-- 'full' is every search that existed before, so nothing about them changes.
alter table searches add column if not exists mode text not null default 'full';
-- null until the user asks for the A-Z sweep; then running | done | failed.
alter table searches add column if not exists az_status text;
-- People Also Ask questions from the Light run, newest set only.
alter table searches add column if not exists paa jsonb;
