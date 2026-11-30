// 导出React扫码设备接口，并提供由调用方验真的传输帧组装助手。 / Export the React scanning device interface and provide a transmission frame assembly assistant verified by the caller.

export {
  ScannerController,
  ScannerFailure,
  type QrDecoder,
  type ScannerCallbacks,
  type ScannerControllerDependencies,
  type ScannerControllerLike,
  type ScannerFailureKind,
} from './scanner';
export { ScannerView, type ScannerViewProps } from './ScannerView';
export {SigningQr, QrSession, createQrAssembler, loadQrTransport, type QrProfile} from './qr';

export {readImage, type ImageResult, type ImageResources} from './scanner';
