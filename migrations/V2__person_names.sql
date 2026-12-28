-- Persons are now written '~lucas', '@cinema', 'users' and 'public', instead of
-- 'u:lucas', 'g:cinema', 'g:signed-users' and 'g:public'.

UPDATE object SET owner = CASE
  WHEN owner = 'g:public' THEN 'public'
  WHEN owner = 'g:signed-users' THEN 'users'
  WHEN owner LIKE 'g:%' THEN '@' || substr(owner, 3)
  ELSE '~' || substr(owner, 3)
END;

UPDATE reader SET person = CASE
  WHEN person = 'g:public' THEN 'public'
  WHEN person = 'g:signed-users' THEN 'users'
  WHEN person LIKE 'g:%' THEN '@' || substr(person, 3)
  ELSE '~' || substr(person, 3)
END;

-- Only contains groups from the auth system.
UPDATE membership SET person = '@' || substr(person, 3);

-- In formulas, first change the prefixes.
UPDATE object SET formula =
  replace(replace(replace(replace(replace(formula,
    'created-by:u:', 'created-by:~'),
    'owned-by:u:', 'owned-by:~'),
    'owned-by:g:', 'owned-by:@'),
    'readable-by:u:', 'readable-by:~'),
    'readable-by:g:', 'readable-by:@')
WHERE kind = 'query';

-- Then the special groups lose theirs. They are followed by a space, a parenthesis
-- or the end, which is what makes '@public-library' different.
UPDATE object SET formula =
  rtrim(replace(replace(replace(replace(formula || ' ',
    '-by:@public ', '-by:public '),
    '-by:@public)', '-by:public)'),
    '-by:@signed-users ', '-by:users '),
    '-by:@signed-users)', '-by:users)'))
WHERE kind = 'query';

-- In 'public/movies', what comes before the slash is always the owner, so names can't
-- contain one any more.
UPDATE object SET key = replace(key, '/', '-') WHERE key LIKE '%/%';
