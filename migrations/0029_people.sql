-- People: more roles, invitations by email, and articles shared one by one.
alter table project_members drop constraint if exists project_members_role_check;
alter table project_members add constraint project_members_role_check
    check (role in ('owner', 'editor', 'reviewer', 'viewer', 'guest'));

-- Someone invited by email who has not signed in yet. Signing in with that
-- address turns the invitation into a membership.
create table if not exists project_invites (
    project_id uuid not null references projects (id) on delete cascade,
    email text not null,
    role text not null check (role in ('owner', 'editor', 'reviewer', 'viewer', 'guest')),
    invited_by uuid references users (id) on delete set null,
    created_at timestamptz not null default now(),
    primary key (project_id, email)
);

-- One article opened to one person, by email, whatever their project role.
create table if not exists article_shares (
    article_id uuid not null references articles (id) on delete cascade,
    email text not null,
    access text not null check (access in ('edit', 'comment', 'view')),
    invited_by uuid references users (id) on delete set null,
    created_at timestamptz not null default now(),
    primary key (article_id, email)
);
create index if not exists article_shares_email_idx on article_shares (lower(email));
