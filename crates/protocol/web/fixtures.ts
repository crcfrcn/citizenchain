export function code128Image(): ImageData {
    // 真源：ZXing-C++ 3.1.1 test/unit/oned/ODCode128ReaderTest.cpp的2001样例。 / True source: 2001 sample of ZXing-C++ 3.1.1 test/unit/oned/ODCode128ReaderTest.cpp.
    const runs = [10,2,1,1,2,3,2,2,2,1,2,3,1,2,2,2,1,2,2,3,1,1,2,2,2,2,3,3,1,1,1,2,10];
    const row:number[]=[];
    runs.forEach((count,index)=>row.push(...Array(count*3).fill(index%2===0?255:0)));
    const width=row.length,height=96,data=new Uint8ClampedArray(width*height*4).fill(255);
    for(let y=8;y<height-8;y++)for(let x=0;x<width;x++){
      const at=(y*width+x)*4;data[at]=data[at+1]=data[at+2]=row[x]!;
    }
    return {data,width,height} as ImageData;
}
