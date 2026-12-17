import all from '@1-/oslang/all.js'
import { chmod, mkdir } from 'node:fs/promises'
import path from 'node:path'
import { DIR, ENV_HEADER, ENV_PATH } from './const.js'

const LANG_MAP = {
    cs: 'cs',
    de: 'de',
    en: 'en',
    es: 'es',
    fr: 'fr',
    id: 'id',
    it: 'it',
    ja: 'ja',
    ko: 'ko',
    pl: 'pl',
    pt: 'pt_BR',
    ru: 'ru',
    sv: 'sv'
  },
  TRADITIONAL_ZH = new Set(['zh-tw', 'zh-hk', 'zh-mo']),
  envParse = (text) => {
    const env = {}
    for (const line of text.split('\n')) {
      if (!line || line.startsWith('#')) {
        continue
      }
      const idx = line.indexOf('=')
      if (idx > 0) {
        env[line.slice(0, idx)] = line.slice(idx + 1)
      }
    }
    return env
  },
  envText = (env) =>
    ENV_HEADER +
    Object.entries(env)
      .map(([key, val]) => `${key}=${val}`)
      .join('\n') +
    '\n',
  randomPassword = () => crypto.randomUUID().replaceAll('-', ''),
  pgLang = () => {
    for (const lang of all()) {
      if (
        TRADITIONAL_ZH.has(lang) ||
        lang === 'zh-hant' ||
        lang.startsWith('zh-hant-')
      ) {
        return 'zh_Hant_TW'
      }
      if (lang === 'zh' || lang.startsWith('zh-')) {
        return 'zh_Hans_CN'
      }
      const pg_lang = LANG_MAP[lang]
      if (pg_lang) {
        return pg_lang
      }
    }
    return 'en'
  }

export async function loadEnv() {
  const file = Bun.file(ENV_PATH),
    old_env = (await file.exists()) ? envParse(await file.text()) : {},
    db_user = 'postgres',
    db_password = old_env.POSTGRES_PASSWORD ?? randomPassword(),
    db_name = 'site$0',
    db_port = 5432,
    pgadmin_port = 5050,
    pgadmin_email = 'admin@example.com',
    pgadmin_password = old_env.PGADMIN_DEFAULT_PASSWORD ?? randomPassword(),
    pgadmin_lang = pgLang(),
    next_env = {
      POSTGRES_PASSWORD: db_password,
      PGADMIN_DEFAULT_PASSWORD: pgadmin_password
    }

  await mkdir(path.join(DIR, 'data', 'pg'), { recursive: true })
  await mkdir(path.join(DIR, 'data', 'pgadmin'), { recursive: true })
  await Bun.write(ENV_PATH, envText(next_env))
  await chmod(ENV_PATH, 0o600)

  return {
    db_user,
    db_password,
    db_name,
    db_port,
    pgadmin_port,
    pgadmin_email,
    pgadmin_password,
    pgadmin_lang
  }
}
