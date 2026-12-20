package com.kretea.trends.controller;

import com.kretea.trends.model.Trend;
import com.kretea.trends.repository.TrendRepository;
import org.junit.jupiter.api.Test;
import org.springframework.beans.factory.annotation.Autowired;
import org.springframework.boot.test.autoconfigure.core.AutoConfigureCache;
import org.springframework.boot.test.autoconfigure.web.servlet.WebMvcTest;
import org.springframework.boot.test.mock.mockito.MockBean;
import org.springframework.data.domain.Page;
import org.springframework.data.domain.PageImpl;
import org.springframework.data.domain.Pageable;
import org.springframework.http.MediaType;
import org.springframework.test.context.ActiveProfiles;
import org.springframework.test.web.servlet.MockMvc;

import java.net.URI;
import java.util.List;

import static org.mockito.ArgumentMatchers.any;
import static org.mockito.ArgumentMatchers.anyString;
import static org.mockito.Mockito.never;
import static org.mockito.Mockito.verify;
import static org.mockito.Mockito.when;
import static org.springframework.test.web.servlet.request.MockMvcRequestBuilders.get;
import static org.springframework.test.web.servlet.request.MockMvcRequestBuilders.options;
import static org.springframework.test.web.servlet.request.MockMvcRequestBuilders.post;
import static org.springframework.test.web.servlet.result.MockMvcResultMatchers.header;
import static org.springframework.test.web.servlet.result.MockMvcResultMatchers.jsonPath;
import static org.springframework.test.web.servlet.result.MockMvcResultMatchers.status;

@WebMvcTest(TrendController.class)
@ActiveProfiles("test")
@AutoConfigureCache
class TrendControllerTest {

    private static final String SECRET = "test-secret";

    @Autowired
    MockMvc mvc;

    @MockBean
    TrendRepository repo;

    private static final String VALID_BODY = """
            {"sourceUrl":"https://example.com/a","imageUrl":"https://example.com/a.png",
             "title":"T","styleTags":["Bento"],"primaryColors":["#fff"]}""";

    @Test
    void ingestWithoutAuthIs401() throws Exception {
        mvc.perform(post("/v1/trends/ingest").contentType(MediaType.APPLICATION_JSON).content(VALID_BODY))
                .andExpect(status().isUnauthorized());
        verify(repo, never()).save(any());
    }

    @Test
    void ingestWithWrongAuthIs401() throws Exception {
        mvc.perform(post("/v1/trends/ingest").header("X-KRETEA-AUTH", "nope")
                        .contentType(MediaType.APPLICATION_JSON).content(VALID_BODY))
                .andExpect(status().isUnauthorized());
    }

    @Test
    void pathVariantsCannotBypassAuth() throws Exception {
        when(repo.save(any(Trend.class))).thenAnswer(i -> i.getArgument(0));
        for (String uri : List.of("/v1/trends/%69ngest", "/v1;x=1/trends/ingest", "/v1/trends;x/ingest",
                "/v1/trends/ingest;x=1", "/v1/%74rends/ingest")) {
            mvc.perform(post(URI.create(uri)).contentType(MediaType.APPLICATION_JSON).content(VALID_BODY))
                    .andExpect(status().isUnauthorized());
        }
        // Not routed to the controller at all, so a plain 404 is fine too.
        for (String uri : List.of("/V1/trends/INGEST", "/v1//trends/ingest", "/v1/trends/ingest/")) {
            mvc.perform(post(URI.create(uri)).contentType(MediaType.APPLICATION_JSON).content(VALID_BODY))
                    .andExpect(status().is4xxClientError());
        }
        verify(repo, never()).save(any());
    }

    @Test
    void ingestValidCreates() throws Exception {
        when(repo.existsBySourceUrl(anyString())).thenReturn(false);
        when(repo.save(any(Trend.class))).thenAnswer(i -> i.getArgument(0));
        mvc.perform(post("/v1/trends/ingest").header("X-KRETEA-AUTH", SECRET)
                        .contentType(MediaType.APPLICATION_JSON).content(VALID_BODY))
                .andExpect(status().isCreated());
    }

    @Test
    void ingestDuplicateIs409() throws Exception {
        when(repo.existsBySourceUrl("https://example.com/a")).thenReturn(true);
        mvc.perform(post("/v1/trends/ingest").header("X-KRETEA-AUTH", SECRET)
                        .contentType(MediaType.APPLICATION_JSON).content(VALID_BODY))
                .andExpect(status().isConflict());
        verify(repo, never()).save(any());
    }

    @Test
    void ingestInvalidBodyIs400() throws Exception {
        String bad = """
                {"sourceUrl":"ftp://x","imageUrl":"","styleTags":["ok",""]}""";
        mvc.perform(post("/v1/trends/ingest").header("X-KRETEA-AUTH", SECRET)
                        .contentType(MediaType.APPLICATION_JSON).content(bad))
                .andExpect(status().isBadRequest())
                .andExpect(jsonPath("$.error").exists());
    }

    @Test
    void ingestMalformedJsonIs400WithoutLeak() throws Exception {
        mvc.perform(post("/v1/trends/ingest").header("X-KRETEA-AUTH", SECRET)
                        .contentType(MediaType.APPLICATION_JSON).content("{not json"))
                .andExpect(status().isBadRequest())
                .andExpect(jsonPath("$.error").value("Malformed request body"));
    }

    @Test
    void ingestTooLongTagIs400() throws Exception {
        String body = "{\"sourceUrl\":\"https://e.com/a\",\"imageUrl\":\"https://e.com/a.png\",\"styleTags\":[\""
                + "x".repeat(256) + "\"]}";
        mvc.perform(post("/v1/trends/ingest").header("X-KRETEA-AUTH", SECRET)
                        .contentType(MediaType.APPLICATION_JSON).content(body))
                .andExpect(status().isBadRequest());
    }

    @Test
    void ingestValidatesColorsAndTagCount() throws Exception {
        when(repo.save(any(Trend.class))).thenAnswer(i -> i.getArgument(0));
        String ok = "{\"sourceUrl\":\"https://e.com/c\",\"imageUrl\":\"https://e.com/c.png\","
                + "\"primaryColors\":[\"#fff\",\"#1A2b3C\",\"#11223344\"]}";
        mvc.perform(post("/v1/trends/ingest").header("X-KRETEA-AUTH", SECRET)
                        .contentType(MediaType.APPLICATION_JSON).content(ok))
                .andExpect(status().isCreated());
        for (String color : List.of("red", "#12", "#12345", "123456", "#ggg", "#1234567")) {
            String body = "{\"sourceUrl\":\"https://e.com/c\",\"imageUrl\":\"https://e.com/c.png\","
                    + "\"primaryColors\":[\"" + color + "\"]}";
            mvc.perform(post("/v1/trends/ingest").header("X-KRETEA-AUTH", SECRET)
                            .contentType(MediaType.APPLICATION_JSON).content(body))
                    .andExpect(status().isBadRequest());
        }
        String tooManyTags = "{\"sourceUrl\":\"https://e.com/c\",\"imageUrl\":\"https://e.com/c.png\","
                + "\"styleTags\":[" + String.join(",", java.util.Collections.nCopies(21, "\"t\"")) + "]}";
        mvc.perform(post("/v1/trends/ingest").header("X-KRETEA-AUTH", SECRET)
                        .contentType(MediaType.APPLICATION_JSON).content(tooManyTags))
                .andExpect(status().isBadRequest());
    }

    @Test
    void existsRequiresAuthAndReturnsFlag() throws Exception {
        mvc.perform(get("/v1/trends/exists").param("sourceUrl", "https://e.com"))
                .andExpect(status().isUnauthorized());
        when(repo.existsBySourceUrl("https://e.com")).thenReturn(true);
        mvc.perform(get("/v1/trends/exists").param("sourceUrl", "https://e.com").header("X-KRETEA-AUTH", SECRET))
                .andExpect(status().isOk())
                .andExpect(jsonPath("$.exists").value(true));
    }

    @Test
    void listPagingLimits() throws Exception {
        when(repo.findAll(any(Pageable.class))).thenReturn(Page.empty());
        mvc.perform(get("/v1/trends")).andExpect(status().isOk());
        mvc.perform(get("/v1/trends").param("size", "100")).andExpect(status().isOk());
        mvc.perform(get("/v1/trends").param("size", "101")).andExpect(status().isBadRequest());
        mvc.perform(get("/v1/trends").param("size", "0")).andExpect(status().isBadRequest());
        mvc.perform(get("/v1/trends").param("page", "-1")).andExpect(status().isBadRequest());
        mvc.perform(get("/v1/trends").param("page", "abc")).andExpect(status().isBadRequest());
    }

    @Test
    void listKeepsFrontendFields() throws Exception {
        when(repo.findAll(any(Pageable.class))).thenReturn(new PageImpl<>(List.of()));
        mvc.perform(get("/v1/trends"))
                .andExpect(jsonPath("$.content").isArray())
                .andExpect(jsonPath("$.number").value(0))
                .andExpect(jsonPath("$.totalPages").exists());
    }

    @Test
    void feedAndSearchAreCacheable() throws Exception {
        when(repo.findAll(any(Pageable.class))).thenReturn(Page.empty());
        when(repo.searchByTag(anyString(), any(Pageable.class))).thenReturn(Page.empty());
        mvc.perform(get("/v1/trends"))
                .andExpect(status().isOk())
                .andExpect(header().string("Cache-Control", "max-age=60, public"));
        mvc.perform(get("/v1/trends/search").param("tag", "red"))
                .andExpect(status().isOk())
                .andExpect(header().string("Cache-Control", "max-age=60, public"));
        // Cached responses keep the header too
        mvc.perform(get("/v1/trends"))
                .andExpect(header().string("Cache-Control", "max-age=60, public"));
    }

    @Test
    void corsAllowsTheFrontendToReadOnly() throws Exception {
        mvc.perform(options("/v1/trends").header("Origin", "http://localhost:3000")
                        .header("Access-Control-Request-Method", "GET"))
                .andExpect(status().isOk())
                .andExpect(header().string("Access-Control-Allow-Origin", "http://localhost:3000"));
        mvc.perform(options("/v1/trends/ingest").header("Origin", "http://localhost:3000")
                        .header("Access-Control-Request-Method", "POST"))
                .andExpect(status().isForbidden());
        mvc.perform(options("/v1/trends").header("Origin", "https://evil.example")
                        .header("Access-Control-Request-Method", "GET"))
                .andExpect(status().isForbidden());
    }

    @Test
    void searchValidation() throws Exception {
        mvc.perform(get("/v1/trends/search")).andExpect(status().isBadRequest());
        mvc.perform(get("/v1/trends/search").param("tag", "  ")).andExpect(status().isBadRequest());
        mvc.perform(get("/v1/trends/search").param("tag", "a").param("size", "500")).andExpect(status().isBadRequest());
    }

    @Test
    void unknownPathIs404AndWrongMethodIs405() throws Exception {
        mvc.perform(get("/v1/nothing")).andExpect(status().isNotFound());
        mvc.perform(post("/v1/trends")).andExpect(status().isMethodNotAllowed());
    }
}
