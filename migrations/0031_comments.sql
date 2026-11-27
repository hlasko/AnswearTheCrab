-- Comments on a passage of a brief's draft: the quoted text, what was said,
-- by whom, and whether it is settled.
create table if not exists draft_comments (
    id uuid primary key default gen_random_uuid(),
    brief_id uuid not null references briefs (id) on delete cascade,
    quote text not null,
    body text not null,
    author text not null,
    resolved bool not null default false,
    created_at timestamptz not null default now()
);
create index if not exists draft_comments_brief_idx on draft_comments (brief_id, created_at);
