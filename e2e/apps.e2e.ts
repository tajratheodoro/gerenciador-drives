import {test,expect} from '@playwright/test'

test('compartilha o filtro entre discos e aplicativos sem consultar caminhos externos',async({page})=>{
  await page.addInitScript(()=>{
    const volumes=['C','D'].map(letter=>({id:letter,mount:letter+':\\',total:1000000000,free:500000000,label:'Dados'}))
    const entries=['Aurora Studio','Circuito Lunar','Editor de vídeo','Gravador','Notas','Terminal'].map((name,i)=>{
      const game=i===1
      const drive=game?'D':'C'
      return {id:String(i),name,source:game?'Steam':i%2?'Registro':'AppX',game,version:'1.2.'+i,
        paths:[drive+':\\Program Files\\'+name],volumeIds:[drive],icon:null,
        bytes:i%2?(i+1)*1200000000:null,sizeSource:game?'Manifesto Steam':'Estimativa do Registro'}
    })
    Object.assign(window,{isTauri:true,__TAURI_INTERNALS__:{invoke:async(command:string)=>{
      if(command==='list_volumes')return volumes
      if(command==='list_apps')return {volumes,entries,warnings:[]}
      if(command==='measure_app')return {bytes:15000000,skipped:0}
      throw Error(command)
    }}})
  })
  await page.setViewportSize({width:1120,height:760})
  await page.goto('/')
  await page.getByLabel('Filtrar volumes').selectOption('D')
  await page.getByRole('tab',{name:'Aplicativos'}).click()
  await expect(page.getByText('Circuito Lunar',{exact:true})).toBeVisible()
  await expect(page.getByText('Aurora Studio',{exact:true})).toHaveCount(0)
  await page.getByLabel('Volume',{exact:true}).selectOption('')
  await page.getByRole('button',{name:/Medir pasta/}).first().click()
  await expect(page.getByText('15 MB',{exact:true})).toBeVisible()
  await page.evaluate(()=>document.fonts.ready.then(()=>true))
  await page.screenshot({path:'test-results/apps.png',fullPage:true})
  for(const width of [480,320]){
    await page.setViewportSize({width,height:620})
    expect(await page.evaluate(()=>document.documentElement.scrollWidth)).toBeLessThanOrEqual(width)
  }
  await page.getByLabel('Volume',{exact:true}).selectOption('C')
  await page.getByRole('tab',{name:'Discos'}).click()
  await expect(page.getByLabel('Filtrar volumes')).toHaveValue('C')
})
