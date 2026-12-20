package com.kretea.trends.controller;

import com.kretea.trends.dto.TrendIngestRequest;
import com.kretea.trends.model.Trend;
import com.kretea.trends.repository.TrendRepository;
import jakarta.validation.Valid;
import jakarta.validation.constraints.Max;
import jakarta.validation.constraints.Min;
import jakarta.validation.constraints.NotBlank;
import jakarta.validation.constraints.Size;
import org.springframework.cache.Cache;
import org.springframework.cache.CacheManager;
import org.springframework.data.domain.Page;
import org.springframework.data.domain.PageRequest;
import org.springframework.data.domain.Pageable;
import org.springframework.data.domain.Sort;
import org.springframework.http.CacheControl;
import org.springframework.http.HttpStatus;
import org.springframework.http.ResponseEntity;
import org.springframework.cache.annotation.Cacheable;
import org.springframework.web.bind.annotation.*;

import java.time.Duration;
import java.util.Map;

@RestController
@RequestMapping("/v1/trends")
public class TrendController {

    // New trends arrive about once a day; let browsers/CDNs reuse feed pages for a minute.
    private static final CacheControl FEED_CACHE = CacheControl.maxAge(Duration.ofSeconds(60)).cachePublic();

    private final TrendRepository trendRepository;
    private final CacheManager cacheManager;

    public TrendController(TrendRepository trendRepository, CacheManager cacheManager) {
        this.trendRepository = trendRepository;
        this.cacheManager = cacheManager;
    }

    @PostMapping("/ingest")
    public ResponseEntity<Trend> ingestTrend(@Valid @RequestBody TrendIngestRequest request) {
        if (trendRepository.existsBySourceUrl(request.getSourceUrl())) {
            return ResponseEntity.status(HttpStatus.CONFLICT).build();
        }

        Trend trend = Trend.builder()
                .sourceUrl(request.getSourceUrl())
                .imageUrl(request.getImageUrl())
                .title(request.getTitle())
                .styleTags(request.getStyleTags())
                .primaryColors(request.getPrimaryColors())
                .build();

        Trend savedTrend = trendRepository.save(trend);
        // Evict only after a successful insert (not on 409 / errors)
        Cache cache = cacheManager.getCache("trends");
        if (cache != null) {
            cache.clear();
        }
        return ResponseEntity.status(HttpStatus.CREATED).body(savedTrend);
    }

    @GetMapping("/exists")
    public Map<String, Boolean> exists(@RequestParam @NotBlank @Size(max = 1000) String sourceUrl) {
        return Map.of("exists", trendRepository.existsBySourceUrl(sourceUrl));
    }

    @GetMapping
    @Cacheable(value = "trends", key = "'page:' + #page + ':size:' + #size")
    public ResponseEntity<Page<Trend>> getTrends(
            @RequestParam(defaultValue = "0") @Min(0) int page,
            @RequestParam(defaultValue = "20") @Min(1) @Max(100) int size) {
        Pageable pageable = PageRequest.of(page, size, Sort.by("createdAt").descending());
        Page<Trend> trends = trendRepository.findAll(pageable);
        return ResponseEntity.ok().cacheControl(FEED_CACHE).body(trends);
    }

    @GetMapping("/search")
    @Cacheable(value = "trends", key = "'search:' + #tag.trim().toLowerCase() + ':page:' + #page + ':size:' + #size")
    public ResponseEntity<Page<Trend>> searchTrendsByTag(
            @RequestParam @NotBlank @Size(max = 255) String tag,
            @RequestParam(defaultValue = "0") @Min(0) int page,
            @RequestParam(defaultValue = "20") @Min(1) @Max(100) int size) {
        Pageable pageable = PageRequest.of(page, size, Sort.by("createdAt").descending());
        Page<Trend> trends = trendRepository.searchByTag(tag, pageable);
        return ResponseEntity.ok().cacheControl(FEED_CACHE).body(trends);
    }
}
