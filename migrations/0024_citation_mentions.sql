-- How many times the site's brand is named in the AI answer text, inflected
-- forms included. A mention without a link still makes the brand visible.
alter table citation_checks add column if not exists mentions int not null default 0;
