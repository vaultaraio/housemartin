INSERT INTO t VALUES ('a'), -- first
  ('b') /* second */, (‘c’), ($$d$$), ("e"), (`f`), ('g''h'),
  (1, /* don't */ 2), ('i'j), ('\x'), (“it's”);
-- housemartin:irreversible
