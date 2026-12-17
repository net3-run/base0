import { $ } from 'zx'
import { setTimeout as sleep } from 'node:timers/promises'
import path from 'node:path'
import { DIR, NETWORK, PGADMIN_CONTAINER } from './const.js'

export async function startPgadmin({
  pgadmin_email,
  pgadmin_password,
  pgadmin_port,
  pgadmin_lang,
  db_password
}) {
  console.log('==> start pgAdmin')
  await $`docker run -d --name ${PGADMIN_CONTAINER} --network ${NETWORK} --user 0:0 \
    -p 127.0.0.1:${pgadmin_port}:80 \
    -e PGADMIN_DEFAULT_EMAIL=${pgadmin_email} \
    -e PGADMIN_DEFAULT_PASSWORD=${pgadmin_password} \
    -e POSTGRES_PASSWORD=${db_password} \
    -e PGADMIN_CONFIG_SERVER_MODE=False \
    -e PGADMIN_CONFIG_MASTER_PASSWORD_REQUIRED=False \
    -e PGADMIN_CONFIG_UPGRADE_CHECK_ENABLED=False \
    -e PGADMIN_REPLACE_SERVERS_ON_STARTUP=True \
    -e PGADMIN_DISABLE_POSTFIX=1 \
    -v ${path.join(DIR, 'data', 'pgadmin')}:/var/lib/pgadmin \
    -v ${path.join(DIR, 'conf', 'pgadmin', 'servers.json')}:/pgadmin4/servers.json:ro \
    dpage/pgadmin4:latest`

  const url = `http://127.0.0.1:${pgadmin_port}/`
  for (let i = 0; i < 120; i += 1) {
    try {
      const res = await fetch(`${url}misc/ping`)
      if (res.ok) {
        break
      }
    } catch {}
    if (i === 119) {
      await $`docker logs --tail 80 ${PGADMIN_CONTAINER}`.nothrow()
      throw new Error('pgAdmin did not become ready')
    }
    await sleep(1000)
  }

  await $`docker exec --user 5050 ${PGADMIN_CONTAINER} /venv/bin/python3 -W ignore::SyntaxWarning /pgadmin4/setup.py set-prefs pgadmin4@pgadmin.org misc:user_interface:user_language=${pgadmin_lang} --sqlite-path /var/lib/pgadmin/pgadmin4.db`

  return url
}
