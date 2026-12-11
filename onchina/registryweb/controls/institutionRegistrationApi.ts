import type { AdminAuth } from '@gmb/onchina-platform/authentication/types';
import { adminRequest } from '@gmb/onchina-platform/http';

export type NameField = 'fullName' | 'fullNameZh' | 'fullNameEn';

export function checkFullName(
  auth: AdminAuth,
  fullName: string,
  subjectProperty?: string,
  cityName?: string,
  field: NameField = 'fullName',
  signal?: AbortSignal,
): Promise<{ exists: boolean }> {
  const params = new URLSearchParams({ fullName, field });
  if (subjectProperty) params.set('subjectProperty', subjectProperty);
  if (cityName) params.set('cityName', cityName);
  return adminRequest(`/api/institutions/check-cid-full-name?${params}`, auth, { signal });
}

export type RegistrationPerson = {
  cidNumber: string;
  familyName: string | null;
  givenName: string | null;
};

export function lookupRegistrationPerson(
  auth: AdminAuth,
  person: { cidNumber: string; institution: string; provinceName: string; cityName: string; townName?: string; parentCidNumber?: string },
  signal: AbortSignal,
): Promise<RegistrationPerson> {
  const params = new URLSearchParams();
  for (const [key, value] of Object.entries(person)) {
    if (value?.trim()) params.set(key, value.trim());
  }
  return adminRequest(`/api/admin/institutions/registration/person?${params}`, auth, { signal });
}
