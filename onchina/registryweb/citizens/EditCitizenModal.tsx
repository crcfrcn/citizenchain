// 编辑或补齐公民档案，并锁定已存在的不可变身份字段。 / Edit or complete the citizen file, and pinned the existing immatable identity fields.

import { useEffect, useMemo, useState } from 'react';
import { Alert, Button, DatePicker, Form, Input, Modal, Select, Switch } from 'antd';
import dayjs, { type Dayjs } from 'dayjs';

import type { AdminAuth } from '@gmb/onchina-platform/authentication/types';
import { editCitizen, type CitizenRow, type CitizenSex, type EditCitizenInput } from './api';
import {
  getCidMeta,
  listCidCities,
  listCidTowns,
  type CidCityItem,
  type CidProvinceItem,
  type CidTownItem,
} from '@gmb/onchina-platform/codes/api';
import { notice } from '@gmb/onchina-platform/controls/notice';

interface Props {
  auth: AdminAuth | null;
  open: boolean;
  citizen: CitizenRow;
  onClose: () => void;
  /** 保存成功后回传最新档案行,用于刷新详情与列表。 / After saving successfully, return the latest file line to refresh the details and lists. */
  onSaved: (next: CitizenRow) => void;
}

const DATE_FORMAT = 'YYYY-MM-DD';

interface FormValues {
  familyName: string;
  givenName: string;
  citizenSex: CitizenSex | '';
  citizenBirthDate: Dayjs | null;
  birthProvinceCode: string;
  birthCityCode: string;
  birthTownCode: string;
  cityCode: string;
  townCode: string;
  votingEligible: boolean;
}

function isSet(value?: string | null): boolean {
  return typeof value === 'string' && value.trim() !== '';
}

function ageAtToday(birth?: Dayjs | null): number | null {
  if (!birth) return null;
  const today = new Date();
  let age = today.getFullYear() - birth.year();
  const month = today.getMonth() + 1;
  const day = today.getDate();
  if (month < birth.month() + 1 || (month === birth.month() + 1 && day < birth.date())) {
    age -= 1;
  }
  return age;
}

export function EditCitizenModal({ auth, open, citizen, onClose, onSaved }: Props) {
  const [form] = Form.useForm<FormValues>();
  const [submitting, setSubmitting] = useState(false);
  const [birthProvinces, setBirthProvinces] = useState<CidProvinceItem[]>([]);
  const [birthCities, setBirthCities] = useState<CidCityItem[]>([]);
  const [birthTowns, setBirthTowns] = useState<CidTownItem[]>([]);
  const [residenceCities, setResidenceCities] = useState<CidCityItem[]>([]);
  const [residenceTowns, setResidenceTowns] = useState<CidTownItem[]>([]);

  // 锁定判定:不可变字段现存非空即锁定,只有创世等未初始化档案放开对应字段。 / Pinned judgment: The existing non-empty field is pinned, and only the uninitialized files such as Genesis release the corresponding fields.
  const sexLocked = isSet(citizen.citizenSex);
  const birthDateLocked = isSet(citizen.citizenBirthDate);
  const birthPlaceLocked =
    isSet(citizen.birthProvinceCode) &&
    isSet(citizen.birthCityCode) &&
    isSet(citizen.birthTownCode);

  const birthProvinceCode = Form.useWatch('birthProvinceCode', form);
  const birthCityCode = Form.useWatch('birthCityCode', form);
  const residenceCityCode = Form.useWatch('cityCode', form);
  const birthDate = Form.useWatch('citizenBirthDate', form);
  const age = useMemo(() => ageAtToday(birthDate), [birthDate]);

  // 打开时回填现有档案,加载居住省下的市列表 + 现居市的镇列表;出生地未锁定才拉省份。 / When opening, fill in the existing file and load the list of cities under the province where you live + the list of towns where you currently live; the place of birth has not been pinned before pulling the province.
  useEffect(() => {
    if (!open || !auth) return;
    form.setFieldsValue({
      familyName: citizen.familyName ?? '',
      givenName: citizen.givenName ?? '',
      citizenSex: (citizen.citizenSex as CitizenSex) ?? '',
      citizenBirthDate: isSet(citizen.citizenBirthDate)
        ? dayjs(citizen.citizenBirthDate, DATE_FORMAT)
        : null,
      birthProvinceCode: citizen.birthProvinceCode ?? '',
      birthCityCode: citizen.birthCityCode ?? '',
      birthTownCode: citizen.birthTownCode ?? '',
      cityCode: citizen.cityCode ?? '',
      townCode: citizen.townCode ?? '',
      votingEligible: Boolean(citizen.votingEligible),
    });
    setBirthCities([]);
    setBirthTowns([]);
    setResidenceTowns([]);
    // 居住市列表:固定居住省下全部市。 / List of residential cities: all cities in the province of fixed residence.
    if (citizen.provinceName) {
      listCidCities(auth, citizen.provinceName)
        .then(setResidenceCities)
        .catch((err) => notice.error(err, '居住市加载失败'));
      // 现居市的镇列表(初始化,不清空已选镇)。 / List of towns in the current city (initialization, do not empty the selected towns).
      if (isSet(citizen.cityCode)) {
        listCidTowns(auth, citizen.provinceName, citizen.cityCode)
          .then(setResidenceTowns)
          .catch((err) => notice.error(err, '居住镇加载失败'));
      }
    }
    if (!birthPlaceLocked) {
      getCidMeta(auth)
        .then((meta) =>
          setBirthProvinces(meta.allProvinces?.length ? meta.allProvinces : meta.provinces),
        )
        .catch((err) => notice.error(err, '行政区加载失败'));
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open, auth, citizen]);

  // 居住市变更(用户改动,非初始值)→ 重新加载居住镇并清空已选镇。 / Change of residential city (user change, non-initial value) → reload the residential town and empty the selected town.
  useEffect(() => {
    if (!auth || !citizen.provinceName || !residenceCityCode) return;
    if (residenceCityCode === citizen.cityCode) return; // 初始值由打开时的 effect 处理 / The initial value is processed by the effect when it is turned on.
    listCidTowns(auth, citizen.provinceName, residenceCityCode)
      .then((rows) => {
        setResidenceTowns(rows);
        form.setFieldsValue({ townCode: '' });
      })
      .catch((err) => notice.error(err, '居住镇加载失败'));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [auth, residenceCityCode]);

  // 出生省变更 → 加载出生市(仅出生地未锁定时生效)。 / Birth province change → load birth city (effective only when the place of birth is not pinned).
  useEffect(() => {
    if (!auth || birthPlaceLocked || !birthProvinceCode) return;
    const province = birthProvinces.find((p) => p.provinceCode === birthProvinceCode);
    if (!province) return;
    listCidCities(auth, province.provinceName)
      .then((rows) => {
        setBirthCities(rows);
        setBirthTowns([]);
        form.setFieldsValue({ birthCityCode: '', birthTownCode: '' });
      })
      .catch((err) => notice.error(err, '出生城市加载失败'));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [auth, birthProvinceCode, birthProvinces, birthPlaceLocked]);

  // 出生市变更 → 加载出生镇。 / Change the birth city → Load the birth town.
  useEffect(() => {
    if (!auth || birthPlaceLocked || !birthProvinceCode || !birthCityCode) return;
    const province = birthProvinces.find((p) => p.provinceCode === birthProvinceCode);
    if (!province) return;
    listCidTowns(auth, province.provinceName, birthCityCode)
      .then((rows) => {
        setBirthTowns(rows);
        form.setFieldsValue({ birthTownCode: '' });
      })
      .catch((err) => notice.error(err, '出生镇加载失败'));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [auth, birthProvinceCode, birthCityCode, birthProvinces, birthPlaceLocked]);

  // 未满 16 周岁强制清除选举资格。 / Compulsory removal of election qualification under the age of 16.
  useEffect(() => {
    if (age !== null && age < 16) {
      form.setFieldsValue({ votingEligible: false });
    }
  }, [age, form]);

  const onSubmit = async (values: FormValues) => {
    if (!auth) {
      notice.error('请先登录');
      return;
    }
    const payload: EditCitizenInput = {
      familyName: values.familyName?.trim() ?? '',
      givenName: values.givenName?.trim() ?? '',
      citizenSex: values.citizenSex ?? '',
      citizenBirthDate: values.citizenBirthDate
        ? values.citizenBirthDate.format(DATE_FORMAT)
        : '',
      birthProvinceCode: values.birthProvinceCode ?? '',
      birthCityCode: values.birthCityCode ?? '',
      birthTownCode: values.birthTownCode ?? '',
      cityCode: values.cityCode ?? '',
      townCode: values.townCode ?? '',
      votingEligible: Boolean(values.votingEligible),
    };
    setSubmitting(true);
    try {
      const updated = await editCitizen(auth, citizen.cidNumber, payload);
      notice.success('公民资料已保存');
      onClose();
      onSaved(updated);
    } catch (err) {
      notice.error(err, '公民资料保存失败');
    } finally {
      setSubmitting(false);
    }
  };

  const birthPlaceText = [citizen.birthProvinceName, citizen.birthCityName, citizen.birthTownName]
    .filter((v) => v?.trim())
    .join(' / ');

  return (
    <Modal
      title={<div style={{ textAlign: 'center', width: '100%' }}>编辑公民资料</div>}
      open={open}
      onCancel={onClose}
      destroyOnClose
      width={680}
      footer={[
        <Button key="cancel" onClick={onClose}>
          取消
        </Button>,
        <Button key="submit" type="primary" loading={submitting} onClick={() => form.submit()}>
          {submitting ? '保存中...' : '保存'}
        </Button>,
      ]}
    >
      <Alert
        type="info"
        showIcon
        style={{ marginBottom: 16 }}
        message="性别、出生日期、出生地一经保存即锁定,不可再改;护照号由系统在出生日期就绪时自动签发。姓名与居住市镇可修改。"
      />
      <Form form={form} layout="vertical" onFinish={onSubmit}>
        <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', columnGap: 16 }}>
          <Form.Item label="姓" name="familyName" rules={[{ required: true, message: '请输入姓' }]}>
            <Input placeholder="姓" allowClear />
          </Form.Item>
          <Form.Item label="名" name="givenName" rules={[{ required: true, message: '请输入名' }]}>
            <Input placeholder="名" allowClear />
          </Form.Item>
        </div>

        <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', columnGap: 16 }}>
          <Form.Item label="性别" name="citizenSex" rules={[{ required: true, message: '请选择性别' }]}>
            <Select
              placeholder="性别"
              disabled={sexLocked}
              options={[
                { value: 'MALE', label: '男' },
                { value: 'FEMALE', label: '女' },
              ]}
            />
          </Form.Item>
          <Form.Item
            label="出生日期"
            name="citizenBirthDate"
            rules={[{ required: true, message: '请选择出生日期' }]}
          >
            <DatePicker style={{ width: '100%' }} format={DATE_FORMAT} disabled={birthDateLocked} />
          </Form.Item>
        </div>

        {birthPlaceLocked ? (
          <Form.Item label="出生地">
            <Input readOnly value={birthPlaceText || '-'} />
          </Form.Item>
        ) : (
          <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr 1fr', columnGap: 16 }}>
            <Form.Item
              label="出生省"
              name="birthProvinceCode"
              rules={[{ required: true, message: '请选择出生省' }]}
            >
              <Select
                placeholder="出生省"
                showSearch
                optionFilterProp="label"
                options={birthProvinces.map((p) => ({ value: p.provinceCode, label: p.provinceName }))}
              />
            </Form.Item>
            <Form.Item
              label="出生市"
              name="birthCityCode"
              rules={[{ required: true, message: '请选择出生市' }]}
            >
              <Select
                placeholder="出生市"
                showSearch
                optionFilterProp="label"
                disabled={!birthProvinceCode}
                options={birthCities.map((city) => ({ value: city.cityCode, label: city.cityName }))}
              />
            </Form.Item>
            <Form.Item
              label="出生镇"
              name="birthTownCode"
              rules={[{ required: true, message: '请选择出生镇' }]}
            >
              <Select
                placeholder="出生镇"
                showSearch
                optionFilterProp="label"
                disabled={!birthCityCode}
                options={birthTowns.map((town) => ({ value: town.townCode, label: town.townName }))}
              />
            </Form.Item>
          </div>
        )}

        <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr 1fr', columnGap: 16 }}>
          <Form.Item label="居住省">
            <Input readOnly value={citizen.provinceName ?? ''} />
          </Form.Item>
          <Form.Item label="居住市" name="cityCode" rules={[{ required: true, message: '请选择居住市' }]}>
            <Select
              placeholder="居住市"
              showSearch
              optionFilterProp="label"
              options={residenceCities.map((city) => ({ value: city.cityCode, label: city.cityName }))}
            />
          </Form.Item>
          <Form.Item label="居住镇" name="townCode" rules={[{ required: true, message: '请选择居住镇' }]}>
            <Select
              placeholder="居住镇"
              showSearch
              optionFilterProp="label"
              disabled={!residenceCityCode}
              options={residenceTowns.map((town) => ({ value: town.townCode, label: town.townName }))}
            />
          </Form.Item>
        </div>

        <Form.Item label="选举资格" name="votingEligible" valuePropName="checked">
          <Switch checkedChildren="有" unCheckedChildren="无" disabled={age !== null && age < 16} />
        </Form.Item>
      </Form>
    </Modal>
  );
}
