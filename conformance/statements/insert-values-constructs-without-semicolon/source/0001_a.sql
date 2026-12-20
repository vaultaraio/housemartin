INSERT INTO t VALUES ('a'), -- first
  ('b') /* second */, (‘c’), ($$d$$), ("e"), (`f`), ('g''h');
-- housemartin:irreversible
