-- An article from idea to published: one per brief, with its own status,
-- publish date, owner and, once live, its address.
create table if not exists articles (
    id uuid primary key default gen_random_uuid(),
    project_id uuid not null,
    brief_id uuid unique references briefs (id) on delete cascade,
    title text not null,
    topic text not null,
    status text not null default 'idea', -- idea | draft | review | scheduled | published
    author text,
    publish_at date,
    url text,
    published_at timestamptz,
    created_at timestamptz not null default now(),
    updated_at timestamptz not null default now()
);
create index if not exists articles_project_idx on articles (project_id, status);
