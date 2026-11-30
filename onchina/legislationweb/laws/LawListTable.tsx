// 查询当前机构范围的法律列表并打开只读详情。 / Query the list of laws within the scope of the current institution and open the read-only details.

import React, { useEffect, useMemo, useState } from "react";
import { Alert, Table } from "antd";
import type { ColumnsType } from "antd/es/table";
import type { AdminAuth } from "@gmb/onchina-platform/authentication/types";
import { listMyLaws } from "../proposals/api";
import type { LawView } from "../proposals/types";
import { statusTag, tierLabel, voteTypeLabel } from "./labels";

interface Props {
  auth: AdminAuth;
  onOpen: (lawId: number) => void;
}

function versionLabel(row: LawView): string {
  const currentName = row.versionTitle?.trim() || `v${row.version}`;
  const nameOf = (version: number) =>
    version === row.version ? currentName : `v${version}`;
  const parts = [currentName];
  if (row.effectiveVersion) {
    parts.push(`生效 ${nameOf(row.effectiveVersion)}`);
  }
  if (row.pendingVersion) {
    parts.push(`待生效 ${nameOf(row.pendingVersion)}`);
  }
  return parts.join(" / ");
}

/** 本级法律列表表格。 / The list of laws at this level. */
export function LawListTable({ auth, onOpen }: Props) {
  const [rows, setRows] = useState<LawView[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    setLoading(true);
    setError(null);
    listMyLaws(auth)
      .then((data) => {
        if (!cancelled) {
          setRows(data);
          setLoading(false);
        }
      })
      .catch((e: unknown) => {
        if (!cancelled) {
          setError(e instanceof Error ? e.message : "加载法律列表失败");
          setLoading(false);
        }
      });
    return () => {
      cancelled = true;
    };
  }, [
    auth.accessToken,
    auth.institutionCode,
    auth.scopeProvinceName,
    auth.scopeCityName,
  ]);

  const columns = useMemo<ColumnsType<LawView>>(
    () => [
      {
        title: "法律名称",
        dataIndex: "title",
        key: "title",
        render: (title: string) => (
          <span style={{ fontWeight: 600 }}>{title}</span>
        ),
      },
      { title: "层级", key: "tier", render: (_, row) => tierLabel(row.tier) },
      {
        title: "表决类型",
        key: "voteType",
        render: (_, row) => voteTypeLabel(row.voteType),
      },
      {
        title: "状态",
        key: "status",
        render: (_, row) => statusTag(row.status),
      },
      { title: "版本", key: "version", render: (_, row) => versionLabel(row) },
    ],
    [],
  );

  if (error) {
    return <Alert type="error" message={error} showIcon />;
  }

  return (
    <Table<LawView>
      rowKey={(row) => row.lawId}
      loading={loading}
      dataSource={rows}
      columns={columns}
      pagination={false}
      onRow={(row) => ({
        onClick: () => onOpen(row.lawId),
        style: { cursor: "pointer" },
      })}
      locale={{ emptyText: "本级暂无法律" }}
    />
  );
}
