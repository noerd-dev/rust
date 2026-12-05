<script setup lang="ts">
import { computed } from 'vue'
import { __ } from '../../../runtime/i18n'
import { useScreen } from '../../../composables/useScreen'
import Button from '../../../components/ui/Button.vue'
import type { FieldConfig } from '../../../components/detail/types'

/** themes/default/button: calls the screen method the field names (sanitized on the server). */
const props = defineProps<{ field: FieldConfig; extra?: Record<string, any> }>()
const screen = useScreen()
const method = computed(() => props.field.resolved?.method ?? String(props.field.name ?? '').replace(/[^A-Za-z0-9_]/g, ''))
</script>

<template>
    <div class="mt-auto flex h-full">
        <Button v-if="field.readonly" disabled type="button" class="mt-auto h-[40px]!"> {{ __(field.label ?? '') }} </Button>
        <Button v-else type="button" class="mt-auto h-[40px]!" @click="screen.call(method)"> {{ __(field.label ?? '') }} </Button>
    </div>
</template>
