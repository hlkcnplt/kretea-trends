import puppeteer from 'puppeteer';
import { pickImageUrl } from '../lib/srcset.js';

export async function scrapeAwwwards() {
  console.log('Starting Awwwards Scraper...');
  const trends = [];
  let browser;

  try {
    browser = await puppeteer.launch({
      args: ['--no-sandbox', '--disable-setuid-sandbox'],
      headless: true
    });
    const page = await browser.newPage();
     await page.setUserAgent('Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36');
     await page.goto('https://www.awwwards.com/websites/', { waitUntil: 'networkidle2' });
     
     // Wait for the card container to be present and scroll slightly to trigger lazy loading
     await page.waitForSelector('.card-site', { timeout: 15000 });
     await page.evaluate(() => window.scrollBy(0, 800));
     await new Promise(r => setTimeout(r, 2000));

     const items = await page.$$eval('.card-site.js-container-figure', nodes => {
       return nodes.slice(0, 5).map(node => {
         const img = node.querySelector('img');
         const links = Array.from(node.querySelectorAll('a'));
         const externalLink = links.find(a => a.href && !a.href.includes('awwwards.com'));
         const linkUrl = externalLink ? externalLink.href : (links[0] ? links[0].href : null);
         
         if (!img || !linkUrl) return null;
         
         const imageUrl = img.getAttribute('data-srcset') || img.getAttribute('srcset') || img.src;
         
         return {
           title: img.alt || 'Awwwards Design',
           url: linkUrl,
           image: imageUrl
         };
       });
     }).then(items => items.filter(Boolean));

    for (const item of items.filter(Boolean)) {
      const imageUrl = pickImageUrl(item.image, page.url());
      if (item.url && imageUrl) {
        trends.push({
          sourceUrl: item.url,
          imageUrl,
          title: item.title,
          styleTags: [],
          primaryColors: []
        });
      }
    }
    
  } catch (err) {
    console.error('Awwwards scraper error:', err.message);
  } finally {
    // Always close Chromium, also when launch/newPage/setViewport failed half-way.
    await browser?.close().catch(() => {});
  }
  
  console.log(`Finished Awwwards Scraper. Found ${trends.length} items.`);
  return trends;
}
