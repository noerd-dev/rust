<script setup lang="ts">
import { useScreen } from '../composables/useScreen'
import NoerdScreen from '../components/NoerdScreen.vue'
import DetailPage from '../components/detail/DetailPage.vue'
import ModalTitle from '../components/detail/ModalTitle.vue'
import ProfileSection from '../components/ui/ProfileSection.vue'

/** Profile area: the interface language and the number and date format. */
const screen = useScreen()
</script>

<template>
    <DetailPage>
        <template #header>
            <ModalTitle>
                {{ screen.title.value }}
            </ModalTitle>
        </template>

        <ProfileSection>
            <NoerdScreen :payload="screen.props.value.language" />
        </ProfileSection>

        <ProfileSection>
            <NoerdScreen :payload="screen.props.value.locale" />
        </ProfileSection>
    </DetailPage>
</template>
