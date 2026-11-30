// 展示摄像头预览并连接扫码控制器的识别及错误状态。 / Display the recognition and error status of the camera preview and connect the scanning controller.

import {
  useEffect,
  useMemo,
  useRef,
  type CSSProperties,
} from 'react';

import {
  ScannerController,
  ScannerFailure,
  type ScannerControllerLike,
  type ScannerCallbacks,
} from './scanner';

export interface ScannerViewProps {
  active?: boolean;
  controller?: ScannerControllerLike;
  className?: string;
  style?: CSSProperties;
  onRawValue: ScannerCallbacks['onRawValue'];
  onReady?: () => void;
  onFailure?: (failure: ScannerFailure) => void;
}

/**
 * 统一 React 摄像头预览组件。 / Unify the React camera preview component.
 *
 * 组件不附带产品样式、不解析 QR_V1；每个业务页面自行决定允许的码型和错误反馈。 / Components do not come with product styles and do not parse QR_V1; each business page decides the allowed code type and error feedback.
 */
export function ScannerView({
  active = true,
  controller: injectedController,
  className,
  style,
  onRawValue,
  onReady,
  onFailure,
}: ScannerViewProps) {
  const videoRef = useRef<HTMLVideoElement>(null);
  const callbacksRef = useRef({ onRawValue, onReady, onFailure });
  const controller = useMemo(
    () => injectedController ?? new ScannerController(),
    [injectedController],
  );

  useEffect(() => {
    callbacksRef.current = { onRawValue, onReady, onFailure };
  }, [onFailure, onRawValue, onReady]);

  useEffect(() => {
    const video = videoRef.current;
    if (!active || video === null) {
      controller.stop();
      return;
    }

    void controller
      .start(video, {
        onRawValue: (raw) => callbacksRef.current.onRawValue(raw),
        onReady: () => callbacksRef.current.onReady?.(),
        onFailure: (failure) => callbacksRef.current.onFailure?.(failure),
      })
      .catch((error: unknown) => {
        const failure =
          error instanceof ScannerFailure
            ? error
            : new ScannerFailure('operation-failed', '启动扫码失败', error);
        callbacksRef.current.onFailure?.(failure);
      });
    return () => controller.stop();
  }, [active, controller]);

  return (
    <video
      ref={videoRef}
      className={className}
      style={style}
      muted
      playsInline
    />
  );
}
