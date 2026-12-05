<script setup lang="ts">
import { computed } from 'vue'
import { __ } from '../../../runtime/i18n'
import { useScreen } from '../../../composables/useScreen'
import Button from '../../../components/ui/Button.vue'
import type { FieldConfig } from '../../../components/detail/types'

/** themes/compact/button: aligned with the controls; the button classes come from the injected theme. */
const props = defineProps<{ field: FieldConfig; extra?: Record<string, any> }>()
const screen = useScreen()
const method = computed(() => props.field.resolved?.method ?? String(props.field.name ?? '').replace(/[^A-Za-z0-9_]/g, ''))
</script>

<template>
    <div class="flex h-full items-center gap-2">
        <span class="w-36 shrink-0"></span>
        <div class="min-w-0 flex-1">
            <Button v-if="field.readonly" disabled type="button"> {{ __(field.label ?? '') }} </Button>
            <Button v-else type="button" @click="screen.call(method)"> {{ __(field.label ?? '') }} </Button>
        </div>
    </div>
</template>
