// 静态扫码金标：既有@rc-component/qrcode 1.1.3公开QRCodeSVG输出，内容QR_V1。 / Static scanning golden fixtures: existing @rc-component/qrcode 1.1.3 public QRCodeSVG output, content QR_V1.
// 运行测试不依赖编码器；这里只展开黑白网格，真正解码使用包内ZXing-C++ 3.1.1。 / Running the test does not rely on the encoder; only the black and white grid is deployed here, and the real decoding uses ZXing-C++ 3.1.1 in the package.
const modules = [
  '00000000000000000000000000000',
  '00000000000000000000000000000',
  '00000000000000000000000000000',
  '00000000000000000000000000000',
  '00001111111001110011111110000',
  '00001000001010100010000010000',
  '00001011101011101010111010000',
  '00001011101010100010111010000',
  '00001011101010001010111010000',
  '00001000001011011010000010000',
  '00001111111010101011111110000',
  '00000000000000010000000000000',
  '00000010011111010101111100000',
  '00000111100110011001000100000',
  '00000011101100111101110010000',
  '00000100100000000101010100000',
  '00000000101100011101101110000',
  '00000000000011010010011100000',
  '00001111111011100000000010000',
  '00001000001011110100110100000',
  '00001011101000110000001010000',
  '00001011101000110100010000000',
  '00001011101010000001110110000',
  '00001000001001001111000000000',
  '00001111111001111111100010000',
  '00000000000000000000000000000',
  '00000000000000000000000000000',
  '00000000000000000000000000000',
  '00000000000000000000000000000',
];
export function qrImage(color: readonly number[] = [0, 0, 0]): ImageData {
  const scale = 4, width = modules.length * scale;
  const data = new Uint8ClampedArray(width * width * 4);
  for (let y = 0; y < width; y += 1) for (let x = 0; x < width; x += 1) {
    const value = modules[Math.floor(y / scale)]?.[Math.floor(x / scale)] === '1' ? 0 : 255;
    const offset = (y * width + x) * 4;
    data[offset] = value === 0 ? color[0]! : 255; data[offset + 1] = value === 0 ? color[1]! : 255; data[offset + 2] = value === 0 ? color[2]! : 255; data[offset + 3] = 255;
  }
  return { data, width, height: width } as ImageData;
}
