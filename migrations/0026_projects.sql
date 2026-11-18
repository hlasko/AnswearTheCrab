-- Users, projects and API tokens: one instance serving many people.
--
-- Every root record (a search, a brief, a watch...) now belongs to a project.
-- Child rows (suggestions, competitors, drafts, checks) inherit it through
-- their parent, so only roots carry the column. Everything that existed
-- before lands in the "Default" project, owned by the local user, so a
-- single-user install keeps working with auth switched off.

create table if not exists users (
    id uuid primary key default gen_random_uuid(),
    -- Identity provider subject, e.g. Clerk's "user_..."; 'local' for the
    -- built-in user used while auth is off.
    external_id text not null unique,
    email text,
    name text,
    created_at timestamptz not null default now()
);

create table if not exists projects (
    id uuid primary key default gen_random_uuid(),
    name text not null,
    owner_id uuid not null references users (id) on delete cascade,
    created_at timestamptz not null default now()
);

create table if not exists project_members (
    project_id uuid not null references projects (id) on delete cascade,
    user_id uuid not null references users (id) on delete cascade,
    role text not null default 'owner' check (role in ('owner', 'editor', 'viewer')),
    created_at timestamptz not null default now(),
    primary key (project_id, user_id)
);

-- Bearer tokens for the REST API. Only a SHA-256 of the secret is stored;
-- the secret is shown once, at creation.
create table if not exists api_tokens (
    id uuid primary key default gen_random_uuid(),
    project_id uuid not null references projects (id) on delete cascade,
    created_by uuid references users (id) on delete set null,
    name text not null,
    token_hash text not null unique,
    -- First characters of the secret, so a list of tokens is recognisable.
    prefix text not null,
    last_used_at timestamptz,
    expires_at timestamptz,
    revoked_at timestamptz,
    created_at timestamptz not null default now()
);
create index if not exists api_tokens_project_idx on api_tokens (project_id);

-- Per-project settings replace the global key/value table.
create table if not exists project_settings (
    project_id uuid not null references projects (id) on delete cascade,
    key text not null,
    value text not null,
    updated_at timestamptz not null default now(),
    primary key (project_id, key)
);

-- The local user and the Default project, with fixed ids so code and
-- migrations can refer to them.
insert into users (id, external_id, name)
values ('00000000-0000-0000-0000-000000000001', 'local', 'Local user')
on conflict (external_id) do nothing;

insert into projects (id, name, owner_id)
values ('00000000-0000-0000-0000-000000000001', 'Default',
        '00000000-0000-0000-0000-000000000001')
on conflict (id) do nothing;

insert into project_members (project_id, user_id, role)
values ('00000000-0000-0000-0000-000000000001',
        '00000000-0000-0000-0000-000000000001', 'owner')
on conflict do nothing;

insert into project_settings (project_id, key, value, updated_at)
select '00000000-0000-0000-0000-000000000001', key, value, updated_at from settings
on conflict do nothing;

-- Root tables get a project. The default backfills existing rows; new rows
-- always pass one explicitly.
alter table searches add column if not exists project_id uuid not null
    default '00000000-0000-0000-0000-000000000001' references projects (id) on delete cascade;
alter table briefs add column if not exists project_id uuid not null
    default '00000000-0000-0000-0000-000000000001' references projects (id) on delete cascade;
alter table watches add column if not exists project_id uuid not null
    default '00000000-0000-0000-0000-000000000001' references projects (id) on delete cascade;
alter table gap_runs add column if not exists project_id uuid not null
    default '00000000-0000-0000-0000-000000000001' references projects (id) on delete cascade;
alter table youtube_compares add column if not exists project_id uuid not null
    default '00000000-0000-0000-0000-000000000001' references projects (id) on delete cascade;
alter table ai_answer_runs add column if not exists project_id uuid not null
    default '00000000-0000-0000-0000-000000000001' references projects (id) on delete cascade;
alter table tracked_pages add column if not exists project_id uuid not null
    default '00000000-0000-0000-0000-000000000001' references projects (id) on delete cascade;
alter table summaries add column if not exists project_id uuid not null
    default '00000000-0000-0000-0000-000000000001' references projects (id) on delete cascade;
alter table prompt_selections add column if not exists project_id uuid not null
    default '00000000-0000-0000-0000-000000000001' references projects (id) on delete cascade;
alter table radar_searches add column if not exists project_id uuid not null
    default '00000000-0000-0000-0000-000000000001' references projects (id) on delete cascade;

create index if not exists searches_project_idx on searches (project_id, created_at desc);
create index if not exists briefs_project_idx on briefs (project_id, created_at desc);

-- Uniqueness that was global is now per project.
drop index if exists watches_key_idx;
create unique index if not exists watches_key_idx
    on watches (project_id, lower(keyword), language, country, source);

alter table tracked_pages drop constraint if exists tracked_pages_url_key;
create unique index if not exists tracked_pages_project_url_idx on tracked_pages (project_id, url);

drop index if exists summaries_key_idx;
create unique index if not exists summaries_key_idx
    on summaries (project_id, coalesce(search_id, '00000000-0000-0000-0000-000000000000'::uuid), kind);

-- Migrations run on every start, so the key swap must be a no-op the
-- second time.
do $$
begin
    if not exists (
        select 1 from pg_index i join pg_class c on c.oid = i.indrelid
         where c.relname = 'prompt_selections' and i.indisprimary
           and array_length(i.indkey, 1) = 5
    ) then
        alter table prompt_selections drop constraint if exists prompt_selections_pkey;
        alter table prompt_selections add primary key (project_id, topic, language, country, source);
    end if;
end $$;
