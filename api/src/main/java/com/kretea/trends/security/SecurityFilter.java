package com.kretea.trends.security;

import jakarta.servlet.FilterChain;
import jakarta.servlet.ServletException;
import jakarta.servlet.http.HttpServletRequest;
import jakarta.servlet.http.HttpServletResponse;
import org.springframework.beans.factory.annotation.Value;
import org.springframework.http.server.PathContainer;
import org.springframework.http.server.RequestPath;
import org.springframework.stereotype.Component;
import org.springframework.web.filter.OncePerRequestFilter;
import org.springframework.web.util.pattern.PathPattern;
import org.springframework.web.util.pattern.PathPatternParser;

import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.util.List;

@Component
public class SecurityFilter extends OncePerRequestFilter {

    private static final String AUTH_HEADER = "X-KRETEA-AUTH";

    // Same matcher Spring MVC routes with, so encoded characters or ;params
    // can't make a request reach the controller while skipping this check.
    private static final List<PathPattern> PROTECTED = List.of(
            PathPatternParser.defaultInstance.parse("/v1/trends/ingest"),
            PathPatternParser.defaultInstance.parse("/v1/trends/exists"));

    @Value("${kretea.auth.secret}")
    private String expectedSecret;

    private static boolean isProtected(HttpServletRequest request) {
        PathContainer path = RequestPath.parse(request.getRequestURI(), request.getContextPath())
                .pathWithinApplication();
        return PROTECTED.stream().anyMatch(pattern -> pattern.matches(path));
    }

    @Override
    protected void doFilterInternal(HttpServletRequest request, HttpServletResponse response, FilterChain filterChain)
            throws ServletException, IOException {

        // Every method (except CORS preflight) on protected paths requires the secret
        if (isProtected(request) && !"OPTIONS".equalsIgnoreCase(request.getMethod())) {
            String providedSecret = request.getHeader(AUTH_HEADER);

            if (providedSecret == null || !MessageDigest.isEqual(
                    providedSecret.getBytes(StandardCharsets.UTF_8),
                    expectedSecret.getBytes(StandardCharsets.UTF_8))) {
                response.setStatus(HttpServletResponse.SC_UNAUTHORIZED);
                return;
            }
        }

        filterChain.doFilter(request, response);
    }
}
