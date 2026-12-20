package com.kretea.trends.security;

import org.junit.jupiter.api.Test;

import static org.assertj.core.api.Assertions.assertThat;

class RateLimitFilterTest {

    @Test
    void usesSocketAddressWithoutForwardedHeader() {
        assertThat(RateLimitFilter.clientIp(null, "10.0.0.1")).isEqualTo("10.0.0.1");
        assertThat(RateLimitFilter.clientIp("  ", "10.0.0.1")).isEqualTo("10.0.0.1");
    }

    @Test
    void usesTheEntryAddedByTheProxyNotSpoofableLeftEntries() {
        assertThat(RateLimitFilter.clientIp("203.0.113.7", "172.18.0.4")).isEqualTo("203.0.113.7");
        assertThat(RateLimitFilter.clientIp("1.2.3.4, 203.0.113.7", "172.18.0.4")).isEqualTo("203.0.113.7");
        assertThat(RateLimitFilter.clientIp("1.2.3.4, ", "172.18.0.4")).isEqualTo("172.18.0.4");
    }
}
