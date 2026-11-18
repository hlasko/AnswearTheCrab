-- Volumes for the brief's People Also Ask questions, keyed by question:
-- {"question": {"google": 50, "ai": 22}}. Null until measured.
alter table briefs add column if not exists question_volumes jsonb;
