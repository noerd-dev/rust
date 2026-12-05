<script setup lang="ts">
import { computed } from 'vue'
import { useScreen } from '../composables/useScreen'

/**
 * noerd::setup-language-switcher: the language buttons in the header of a
 * translatable detail; the selected one is underlined.
 */
const screen = useScreen()
const languages = computed(() => (screen.state.languages ?? []) as Array<{ code: string; name?: string | null }>)
const selected = computed(() => screen.props.value.selectedCode as string | undefined)
</script>

<template>
    <div class="flex">
        <div v-if="languages.length > 1" class="my-auto mr-6 ml-auto pl-4">
            <div class="ml-auto flex">
                <button
                    v-for="language in languages"
                    :key="language.code"
                    type="button"
                    class="ml-2 cursor-pointer rounded-sm focus:outline-none focus-visible:ring-2 focus-visible:ring-brand-border"
                    :class="selected === language.code ? 'text-black underline' : 'text-gray-500'"
                    :aria-pressed="selected === language.code ? 'true' : 'false'"
                    :aria-label="language.name ?? language.code.toUpperCase()"
                    @click="screen.call('setLanguage', language.code)"
                >
                    {{ language.code.toUpperCase() }}
                </button>
            </div>
        </div>
    </div>
</template>
