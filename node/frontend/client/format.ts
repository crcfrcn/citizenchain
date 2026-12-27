// node持有React绑定、语言偏好与金额显示；译文只来自language共享包。
import i18n from 'i18next';
import {initReactI18next} from 'react-i18next';
import {resourcesFor,languagesFor,messageFormatter,resolveDeviceLanguage} from 'language';
declare const __LANGUAGE_CATALOG__: Parameters<typeof resourcesFor>[0];
const catalog=__LANGUAGE_CATALOG__;
export const resources=resourcesFor(catalog);
export const english=resources.en.translation;
export type Language = ReturnType<typeof languagesFor>[number]['code'];
export const languages = languagesFor(catalog);
const languageKey = 'citizenchain.language';
function readLanguage(): Language | null {
  try { const saved=localStorage.getItem(languageKey); return languages.find(item => item.code === saved)?.code ?? null; }
  catch { return null; }
}
let selection=readLanguage();
export function selectedLanguage(): Language | null { return selection; }
function deviceLanguage(): Language {
  return resolveDeviceLanguage(catalog,typeof navigator==='undefined'?[]:navigator.languages.length?navigator.languages:[navigator.language]);
}
void i18n.use(messageFormatter(catalog,()=>i18n.language,{fallback:true})).use(initReactI18next).init({
  postProcess: 'language',
  lng: selection ?? deviceLanguage(), fallbackLng: 'en', supportedLngs: Object.keys(resources),
  keySeparator: false, nsSeparator: false, initAsync: false,
  interpolation: {escapeValue: false},
  resources,
});
export async function changeLanguage(language: Language | null): Promise<void> {
  if (language!==null&&!languages.some(item => item.code === language)) throw Error('Unsupported language');
  const previous=selection;selection=language;
  try { await i18n.changeLanguage(language ?? deviceLanguage()); }
  catch(error) { selection=previous;throw error; }
  try { if(language===null)localStorage.removeItem(languageKey);else localStorage.setItem(languageKey, language); } catch { /* 禁用存储时仍保留本次选择。 */ }
}
export async function restoreLanguage(): Promise<void> {selection=readLanguage();await i18n.changeLanguage(selection ?? deviceLanguage());}
export async function refreshDeviceLanguage(): Promise<void> {if(selection===null)await i18n.changeLanguage(deviceLanguage());}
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
