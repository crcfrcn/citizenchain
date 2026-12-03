// node持有React绑定、语言偏好与金额显示；译文只来自language共享包。
import i18n from 'i18next';
import {initReactI18next} from 'react-i18next';
import {resourcesFor,languagesFor,messageFormatter} from 'language';
declare const __LANGUAGE_CATALOG__: Parameters<typeof resourcesFor>[0];
const catalog=__LANGUAGE_CATALOG__;
export const resources=resourcesFor(catalog);
export const english=resources.en.translation;
export type Language = ReturnType<typeof languagesFor>[number]['code'];
export const languages = languagesFor(catalog);
const languageKey = 'citizenchain.language';
export function savedLanguage(): Language {
  try { const saved=localStorage.getItem(languageKey); return languages.find(item => item.code === saved)?.code ?? 'zh-CN'; }
  catch { return 'zh-CN'; }
}
void i18n.use(messageFormatter(catalog,()=>i18n.language)).use(initReactI18next).init({
  postProcess: 'language',
  lng: savedLanguage(), fallbackLng: 'zh-CN', supportedLngs: languages.map(item => item.code),
  keySeparator: false, nsSeparator: false, initAsync: false,
  interpolation: {escapeValue: false},
  resources,
});
export async function changeLanguage(language: Language): Promise<void> {
  if (!languages.some(item => item.code === language)) throw Error('Unsupported language');
  await i18n.changeLanguage(language);
  try { localStorage.setItem(languageKey, language); } catch { /* 禁用存储时仍允许本次切换。 / Switching still works when storage is unavailable. */ }
}
export {i18n};

// CN界面称谓由语言资源明确为中国；其余国名复用系统资料，协议身份仍使用CC58。 / Locale resources name CN explicitly as China; other UI country names use system data, while protocol identities use CC58.
export function countryChainLabel(countryCode: string | null): string {
  if (!countryCode || !/^[A-Z]{2}$/.test(countryCode)) return '—';
  const country = countryCode === 'CN' ? i18n.t('中国') : new Intl.DisplayNames([i18n.language], {type: 'region', fallback: 'none'}).of(countryCode);
  if (!country) return '—';
  return `${country}${/^(zh|ja)/.test(i18n.language) ? '' : ' '}${i18n.t('公民链')}`;
}

// 将链上分金额格式化为带千分位的元金额。 / Format the on-chain split amount into the yuan amount with thousandths.

export function formatBalance(fenStr: string): string {
  const fen = BigInt(fenStr);
  const negative = fen < 0n;
  const abs = negative ? -fen : fen;
  const yuan = abs / 100n;
  const remainder = abs % 100n;
  const yuanFormatted = yuan.toString().replace(/\B(?=(\d{3})+(?!\d))/g, ',');
  const decimal = remainder.toString().padStart(2, '0');
  return `${negative ? '-' : ''}${yuanFormatted}.${decimal} ${i18n.t("元").trim()}`;
}

/** 金额千分位格式化工具。 / Amount thousandth digit formatting tool. */
export function formatAmount(value: string | null | undefined): string | null {
  if (value == null) return null;
  const trimmed = value.trim();
  if (!trimmed) return null;

  const match = trimmed.match(/^(-?[\d.]+)(.*)$/);
  if (!match) return trimmed;

  const [, numPart, suffix] = match;
  const [intPart, decimal] = numPart.split('.');
  const formatted = intPart.replace(/\B(?=(\d{3})+(?!\d))/g, ',');
  const decimalStr = decimal != null ? `.${decimal}` : '';
  return `${formatted}${decimalStr}${suffix}`;
}
