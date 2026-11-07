-- Append-only local Radar search snapshots, independent of corpus retention.
create table if not exists radar_searches (
    id uuid primary key,
    domain text not null,
    engine text not null check (engine in ('', 'perplexity', 'google_aio')),
    country text not null,
    language text not null,
    subdomains boolean not null,
    created_at timestamptz not null default clock_timestamp(),
    result_snapshot jsonb not null
);
create index if not exists radar_searches_latest on radar_searches (created_at desc, id desc);
create or replace function reject_radar_snapshot_update() returns trigger language plpgsql as $$
begin
    raise exception 'Radar search snapshots are immutable';
end;
$$;
drop trigger if exists radar_searches_immutable on radar_searches;
create trigger radar_searches_immutable before update on radar_searches
    for each row execute function reject_radar_snapshot_update();
