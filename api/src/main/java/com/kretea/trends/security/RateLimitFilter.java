package com.kretea.trends.security;

import com.github.benmanes.caffeine.cache.Cache;
import com.github.benmanes.caffeine.cache.Caffeine;
import io.github.bucket4j.Bandwidth;
import io.github.bucket4j.Bucket;
import io.github.bucket4j.Refill;
import jakarta.annotation.PostConstruct;
import jakarta.servlet.FilterChain;
import jakarta.servlet.ServletException;
import jakarta.servlet.http.HttpServletRequest;
import jakarta.servlet.http.HttpServletResponse;
import org.springframework.beans.factory.annotation.Value;
import org.springframework.stereotype.Component;
import org.springframework.web.filter.OncePerRequestFilter;

import java.io.IOException;
import java.time.Duration;

@Component
public class RateLimitFilter extends OncePerRequestFilter {

    @Value("${kretea.rate-limit.capacity}")
    private int capacity;

    @Value("${kretea.rate-limit.minutes}")
    private int minutes;

    // Bounded + expiring: an idle IP's bucket would be full again after `minutes` anyway.
    private Cache<String, Bucket> cache;

    @PostConstruct
    void init() {
        cache = Caffeine.newBuilder()
                .maximumSize(100_000)
                .expireAfterAccess(Duration.ofMinutes(Math.max(minutes, 1)))
                .build();
    }

    private Bucket createNewBucket() {
        Bandwidth limit = Bandwidth.classic(capacity, Refill.greedy(capacity, Duration.ofMinutes(minutes)));
        return Bucket.builder().addLimit(limit).build();
    }

    // NOTE: X-Forwarded-For is client-controlled unless a trusted reverse proxy overwrites it.
    // If this is reachable directly (or the proxy appends rather than replaces), a caller can
    // spoof the header to dodge the limit or fill the cache with fake IPs (bounded above).
    // Configure the proxy topology (e.g. server.forward-headers-strategy) before trusting it.
    private String getClientIP(HttpServletRequest request) {
        String xfHeader = request.getHeader("X-Forwarded-For");
        if (xfHeader == null || xfHeader.isEmpty()) {
            return request.getRemoteAddr();
        }
        return xfHeader.split(",")[0].trim();
    }

    @Override
    protected void doFilterInternal(HttpServletRequest request, HttpServletResponse response, FilterChain filterChain)
            throws ServletException, IOException {

        // Only rate limit GET requests to the main trends endpoint
        // Ignore the ingest endpoint (it is protected by the secret key)
        if (request.getRequestURI().startsWith("/v1/trends") && request.getMethod().equalsIgnoreCase("GET")) {
            String ip = getClientIP(request);
            Bucket bucket = cache.get(ip, k -> createNewBucket());

            if (!bucket.tryConsume(1)) {
                response.setStatus(429); // 429 Too Many Requests
                response.getWriter().write("Too many requests");
                return;
            }
        }

        filterChain.doFilter(request, response);
    }
}
