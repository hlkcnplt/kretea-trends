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

    // In deploy/ the API is only reachable through Caddy, which replaces X-Forwarded-For with the
    // real client address. Even if a proxy appends instead, the rightmost entry is the one our
    // proxy added; the leftmost entries are client-controlled and could be spoofed to dodge the
    // limit. Without the header (direct access, e.g. local dev) the socket address is used.
    static String clientIp(String forwardedFor, String remoteAddr) {
        if (forwardedFor == null || forwardedFor.isBlank()) {
            return remoteAddr;
        }
        String[] hops = forwardedFor.split(",");
        String last = hops[hops.length - 1].trim();
        return last.isEmpty() ? remoteAddr : last;
    }

    @Override
    protected void doFilterInternal(HttpServletRequest request, HttpServletResponse response, FilterChain filterChain)
            throws ServletException, IOException {

        // Only rate limit GET requests to the main trends endpoint
        // Ignore the ingest endpoint (it is protected by the secret key)
        if (request.getRequestURI().startsWith("/v1/trends") && request.getMethod().equalsIgnoreCase("GET")) {
            String ip = clientIp(request.getHeader("X-Forwarded-For"), request.getRemoteAddr());
            Bucket bucket = cache.get(ip, k -> createNewBucket());

            if (!bucket.tryConsume(1)) {
                response.setStatus(429); // 429 Too Many Requests
                response.setHeader("Retry-After", String.valueOf(Math.max(minutes, 1) * 60));
                response.getWriter().write("Too many requests");
                return;
            }
        }

        filterChain.doFilter(request, response);
    }
}
