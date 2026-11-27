-- Where a project's articles go: one connector of each kind per project.
-- Secrets (passwords, signing keys) are stored encrypted, never in config.
create table if not exists connectors (
    id uuid primary key default gen_random_uuid(),
    project_id uuid not null references projects (id) on delete cascade,
    kind text not null check (kind in ('wordpress', 'webhook')),
    config jsonb not null default '{}',
    secret text,
    last_ok_at timestamptz,
    last_error text,
    created_at timestamptz not null default now(),
    unique (project_id, kind)
);
-- what the article became in the CMS
alter table articles add column if not exists cms text;
alter table articles add column if not exists cms_ref text;
